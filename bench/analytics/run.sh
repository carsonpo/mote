#!/bin/bash
# The log, the consumer, the store and the capture door of app.mote, timed (bench/README.md).
# Uses the compiler of this tree (compiler/target/debug/mote unless MOTE_BIN says another) and a
# data folder of its own, gone after. MOTE_LOG_SYNC=normal or full times those instead.
# PG=1: the log and the store in Postgres instead, a cluster of the run's own (tests/pg_cluster.sh,
# on 8446, `fsync` on: a commit waits for the disk, as the SQLite log's writes do), gone after.
here="$(cd "$(dirname "$0")" && pwd)"
mote="${MOTE_BIN:-$here/../../compiler/target/debug/mote}"
out="$(mktemp -d)"
"$mote" build "$here/app.mote" --out "$out/dist" >/dev/null || exit 1
sql=""
if [ -n "${PG:-}" ]; then
  # (A short folder: a Unix socket's path may be no longer than 103 bytes.)
  pgdir="$(mktemp -d /tmp/mote-bench-pg.XXXXXX)"
  . "$here/../../tests/pg_cluster.sh"
  PG_CONF="fsync = on" pg_up "$pgdir" 8446 || exit 1
  "$PG_BIN/psql" -q -h 127.0.0.1 -p 8446 -U mote -d postgres -c "create database bench"
  sql="postgres://mote@127.0.0.1:8446/bench?sslmode=disable"
fi
(cd "$out/dist" && MOTE_SQL="$sql" MOTE_DATA="$out/data" MOTE_LOG=warn MOTE_CAPTURE_KEYS="pk_bench_key1" MOTE_CAPTURE_RATE=100000000 MOTE_CAPTURE_ADDRESS=100000000 exec bun server/main.js --port 6730) &
pid=$!
sleep 1
bun "$here/run.mjs" http://localhost:6730/
if [ -n "$sql" ]; then
  echo "the log's rows: $("$PG_BIN/psql" -h 127.0.0.1 -p 8446 -U mote -d bench -tAc "select pg_size_pretty(pg_total_relation_size('mote_log_rows'))"); the store's: $("$PG_BIN/psql" -h 127.0.0.1 -p 8446 -U mote -d bench -tAc "select pg_size_pretty(pg_total_relation_size('\"Event\"'))")"
else
  echo "the log's file: $(du -h "$out/data/log.sqlite" | cut -f1); the store's: $(du -h "$out/data/analytics.sqlite" | cut -f1)"
fi
kill $pid
wait $pid 2>/dev/null
[ -n "$sql" ] && { pg_down "$pgdir"; rm -rf "$pgdir"; }
rm -rf "$out"
