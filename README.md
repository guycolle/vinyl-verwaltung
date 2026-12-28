# Vinyl-Verwaltung

Selbst gehostete Web-App zur Verwaltung einer Vinyl-Sammlung. Die Anforderungen stehen in [AGENT_PROMPT.md](AGENT_PROMPT.md).

## Entwicklung

Voraussetzungen: Rust (stable), Node.js 22.22.2 oder neuer.

```sh
cd frontend && npm ci && npm run build && cd ..
scripts/check.sh            # alle Prüfungen: ESLint, TypeScript, Vitest, rustfmt, Clippy, cargo test
docker build -t vinyl-verwaltung .
```
