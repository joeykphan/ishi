# Hearth recipes. Run `just --list` to see them.

# Run every Rust test. This also regenerates web/src/api/generated/.
test:
    cargo test --workspace

# Run clippy with warnings as errors.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Regenerate the TypeScript API types in web/src/api/generated/.
types:
    cargo test -p hearth-server --test export_ts

# Run fake-teller, the server against it, and Vite with fake Teller Connect. Ctrl-C stops all three.
dev:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build -p fake-teller -p hearth-server
    [ -d web/node_modules ] || pnpm --dir web install
    trap 'kill 0' EXIT
    export BIND_ADDR="${BIND_ADDR:-127.0.0.1:8080}"
    FAKE_TELLER_PORT=8787 ./target/debug/fake-teller &
    TELLER_BASE_URL=http://127.0.0.1:8787 DATABASE_PATH="${DATABASE_PATH:-hearth-dev.db}" ./target/debug/hearth-server &
    VITE_TELLER_CONNECT=fake VITE_FAKE_TELLER_TOKEN="${FAKE_TELLER_TOKEN:-token_alex}" pnpm --dir web dev &
    wait

# Build the release binaries and the frontend, then drive the real app in Chromium against fake-teller.
e2e:
    pnpm --dir web install --frozen-lockfile
    pnpm --dir web exec playwright install chromium
    pnpm --dir web e2e
