#!/usr/bin/env bash
# Runs every check that has to pass before a change is merged.
# Usage: scripts/check.sh [backend|frontend]
set -euo pipefail
cd "$(dirname "$0")/.."

# The app shows the version of the frontend, the log the one of the backend.
versions() {
    local backend frontend
    backend=$(sed -n 's/^version = "\(.*\)"$/\1/p' backend/Cargo.toml)
    frontend=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' frontend/package.json)
    if [ -z "$backend" ] || [ "$backend" != "$frontend" ]; then
        echo "versions differ: backend/Cargo.toml «$backend», frontend/package.json «$frontend»" >&2
        exit 1
    fi
    if ! grep -qF "## $backend " CHANGELOG.md; then
        echo "CHANGELOG.md does not describe version $backend" >&2
        exit 1
    fi
}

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

versions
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
