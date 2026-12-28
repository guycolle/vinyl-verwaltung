#!/usr/bin/env bash
# Runs every check that has to pass before a change is merged.
# Usage: scripts/check.sh [backend|frontend]
set -euo pipefail
cd "$(dirname "$0")/.."

backend() {
    cargo fmt --check
    scripts/sqlx.sh check
    cargo clippy --all-targets --locked -- -D warnings
    # Also writes the TypeScript types of the API.
    cargo test --locked
}

frontend() {
    npm run lint
    npm test
    npm run build
}

case "${1:-all}" in
    backend) backend ;;
    frontend) (cd frontend && frontend) ;;
    all)
        backend
        (cd frontend && frontend)
        ;;
    *)
        echo "usage: $0 [backend|frontend]" >&2
        exit 2
        ;;
esac
echo "All checks passed."
