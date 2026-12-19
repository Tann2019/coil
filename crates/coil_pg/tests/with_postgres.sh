#!/usr/bin/env bash
# Runs a command, such as `cargo test`, with a Postgres of its own, and stops that afterwards.
#
#   PG_BIN=/path/to/pgsql/bin crates/coil_pg/tests/with_postgres.sh cargo test -p coil_pg -p coil_model
#
# The data goes to a new folder under CARGO_TARGET_DIR. The port is 54331, or COIL_TEST_PORT.
set -eu
port=${COIL_TEST_PORT:-54331}
bin=${PG_BIN:?the folder with initdb and pg_ctl}
target=${CARGO_TARGET_DIR:-$PWD/target}
mkdir -p "$target"
data=$(mktemp -d "$target/coil-test-postgres.XXXXXX")

stop() {
    "$bin/pg_ctl" -D "$data" -m immediate -w stop >/dev/null 2>&1 || true
    rm -rf "$data" "$data.log"
}
trap stop EXIT

"$bin/initdb" -D "$data" -U postgres --auth=trust --no-sync -E UTF8 --locale=C >"$data.log"
cat >"$data/pg_hba.conf" <<HBA
host all coil_scram    127.0.0.1/32 scram-sha-256
host all coil_md5      127.0.0.1/32 md5
host all coil_password 127.0.0.1/32 password
host all all           127.0.0.1/32 trust
HBA
"$bin/pg_ctl" -D "$data" -w -l "$data.log" \
    -o "-p $port -c listen_addresses=127.0.0.1 -c unix_socket_directories='' -c fsync=off" start >/dev/null

export COIL_TEST_DATABASE_URL="postgres://postgres@127.0.0.1:$port/postgres"
# The tests make the three roles.
export COIL_TEST_HAS_AUTH_ROLES=1
"$@"
