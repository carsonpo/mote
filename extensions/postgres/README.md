# postgres

Postgres over its own wire protocol (version 3), written out in Mote on
`tcp.open`: no driver. The whole of it is [docs/postgres.md](../../docs/postgres.md).

```text
use "pkg:postgres/postgres.mote"
use "pkg:postgres/scram.mote"
use "pkg:postgres/types.mote"

let rows: Order[] = pgRows("select id, total from orders where customer = $1", [who])?
let n = pgExec("update orders set paid = true where id = $1", [id])?
```

Settings: `PG_URL` (a secret: the connection string as the host gives it),
`PG_CA` (PEM, for `sslmode=verify-full` with an authority of the server's own).

| File | |
|---|---|
| `postgres.mote` | The connection string; startup, TLS and the password exchange; the extended query protocol; the pool (`tcp.take`); transactions and savepoints; LISTEN/NOTIFY; COPY in; a cancel. |
| `scram.mote` | SCRAM (RFC 5802; SHA-256, RFC 7677): the client's side. |
| `types.mote` | Values both ways, by the column's type OID. |
| `tests.mote` | Its tests, with RFC 7677's and RFC 5802's exchanges: `use "pkg:postgres/tests.mote"`, then `mote test`. |

**Covered**: what a product sends week to week. Parameters (never in the
text), the common types, prepared statements kept per connection, a pool
with a size and an idle time, `pgAtomic` and `pgBegin`/`pgCommit` with
savepoints, refusals as failures whose kind is the SQLSTATE's and whose data
is every field, statement timeouts and cancels, LISTEN/NOTIFY, bulk loads
by COPY, Supabase, Neon, RDS and transaction poolers.

**Left out on purpose**: pipelining, the binary format, COPY out, channel
binding and Kerberos, several hosts, logical replication. See the last part
of the docs page.

**Never run against a real Postgres**: against a stand-in that speaks the
protocol (`tests/all.sh real_svc_postgres`, `real_pg_live`). One command runs
`real_pg_live` against a real server: `MOTE_PG_URL=… tests/all.sh real_pg_live`.

## Mote's own models in Postgres

Not built. What it would take, in order:

1. **The client in the runtime.** A model's operations are made by the
   engine in `runtime/shared/model.mote`, which is runtime, not a program: it
   cannot call an extension. The protocol's core (this folder's messages,
   SCRAM, types; about 600 lines) would move to `runtime/server/pg.mote` in
   the runtime's dialect, and this extension would stand on it.
2. **A second dialect in the engine.** It writes SQLite's SQL: `?`
   placeholders (Postgres: `$n`), `insert … on conflict` as SQLite has it,
   `json_extract` (Postgres: `->>`), booleans as 0 and 1, moments as integers,
   `rowid`, `like` without `ilike`, the full-text index (FTS5: Postgres's
   `tsvector` is another design). Each statement the engine makes would be
   made twice, by a dialect table.
3. **Waiting.** `bun:sqlite` answers at once, and the engine's calls are
   synchronous underneath; over a socket every one waits, so the engine's
   read and write paths, the rules that read rows, and hooks become async.
4. **`atomic`.** Today `BEGIN IMMEDIATE` on the back end's one connection.
   With a pool, a block must hold one connection for the call's length
   (the runtime's call context, `CTX`, can carry it), and Postgres's
   isolation is not SQLite's single writer: `serializable`, retried on
   40001, or an advisory lock to keep today's meaning.
5. **Migrations** (`schema.lock`) written as Postgres DDL, run by one
   process under `pg_advisory_lock`.
6. **What changed.** `live` values follow writes in this process and, across
   apps, through `mote_changes` polled; with Postgres that is LISTEN/NOTIFY
   (`docs/plans/scale.md` 4.10 and 4.11).
7. **The runtime's own databases** (accounts and sessions, the inbox, the
   jobs queue) are SQLite too: kept so at first, beside a Postgres for the
   models.

So: weeks, not a day. The plan (`docs/plans/scale.md` 4.4) chose `Bun.sql`
for this and said not to write the protocol; it is written now, in Mote,
and it is the piece step 1 would port.
