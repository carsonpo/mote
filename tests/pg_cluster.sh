#!/bin/sh
# A throwaway Postgres for a test: its own cluster in a folder of the run, on a port of the
# entry's, started and stopped by the entry (never a system service). Sourced by tests/all.sh.
#
#   pg_up <folder> <port> [scram]   makes the cluster (if it is not there) and starts it; with
#                                   `scram`, the user mote signs in with the password "pencil"
#                                   by SCRAM-SHA-256 (else it is trusted), and the server takes
#                                   TLS with tests/fixtures/tls (CN secure.test)
#   pg_down <folder>                stops it (each entry traps this, so a failure stops it too)
#
# PG_CONF, if set when the cluster is made, is added to its postgresql.conf (a line a setting).
# PG_BIN names the folder of initdb and pg_ctl (default: Homebrew's postgresql@17).

PG_BIN="${PG_BIN:-/opt/homebrew/opt/postgresql@17/bin}"

pg_up() {
  dir="$1"; port="$2"; how="${3:-trust}"
  if [ ! -x "$PG_BIN/initdb" ] || [ ! -x "$PG_BIN/pg_ctl" ]; then
    echo "no Postgres: PG_BIN ($PG_BIN) has no initdb and pg_ctl. Install PostgreSQL 17 or set PG_BIN"
    return 1
  fi
  if [ ! -f "$dir/data/PG_VERSION" ]; then
    rm -rf "$dir"
    mkdir -p "$dir"
    if [ "$how" = scram ]; then
      printf 'pencil\n' > "$dir/pw"
      "$PG_BIN/initdb" -D "$dir/data" -U mote --auth=scram-sha-256 --pwfile="$dir/pw" >"$dir/initdb.log" 2>&1 || { echo "initdb failed: $dir/initdb.log"; return 1; }
      cp "$here/fixtures/tls/cert.pem" "$dir/data/server.crt"
      cp "$here/fixtures/tls/key.pem" "$dir/data/server.key"
      chmod 600 "$dir/data/server.key"
      printf "ssl = on\nssl_cert_file = 'server.crt'\nssl_key_file = 'server.key'\n" >> "$dir/data/postgresql.conf"
    else
      "$PG_BIN/initdb" -D "$dir/data" -U mote --auth=trust >"$dir/initdb.log" 2>&1 || { echo "initdb failed: $dir/initdb.log"; return 1; }
    fi
    printf "listen_addresses = '127.0.0.1'\nmax_connections = 100\nfsync = off\n%s\n" "${PG_CONF:-}" >> "$dir/data/postgresql.conf"
  fi
  "$PG_BIN/pg_ctl" -D "$dir/data" -o "-p $port -k $dir" -l "$dir/pg.log" -w start >/dev/null 2>&1 || { echo "Postgres did not start on $port: $dir/pg.log"; return 1; }
}

pg_down() {
  [ -f "$1/data/postmaster.pid" ] && "$PG_BIN/pg_ctl" -D "$1/data" -m fast -w stop >/dev/null 2>&1
  return 0
}
