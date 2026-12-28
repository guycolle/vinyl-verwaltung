#!/usr/bin/env bash
# Runs every check that has to pass before a change is merged.
# Usage: scripts/check.sh [backend|frontend]
set -euo pipefail
cd "$(dirname "$0")/.."

frontend() {
    cd frontend
    npm run lint
    npm test
    npm run build
}

backend() {
    cargo fmt --check
    cargo clippy --all-targets --locked -- -D warnings
    cargo test --locked
}

case "${1:-all}" in
    frontend) (frontend) ;;
    backend) (backend) ;;
    all)
        (frontend)
        (backend)
        ;;
    *)
        echo "usage: $0 [backend|frontend]" >&2
        exit 2
        ;;
esac
echo "All checks passed."
