#!/usr/bin/env bash
# Compares the SQL queries in the code with the migrations.
#   prepare  updates .sqlx after a query or migration has changed
#   check    fails if .sqlx is out of date
# Requires: cargo install sqlx-cli --no-default-features --features sqlite
set -euo pipefail
cd "$(dirname "$0")/.."

mkdir -p target
database="$PWD/target/schema.db"
rm -f "$database"
export DATABASE_URL="sqlite:$database"
sqlx database create
sqlx migrate run --source backend/migrations >/dev/null

case "${1:-}" in
    prepare) cargo sqlx prepare --workspace -- --all-targets ;;
    check) cargo sqlx prepare --workspace --check -- --all-targets ;;
    *)
        echo "usage: $0 prepare|check" >&2
        exit 2
        ;;
esac
