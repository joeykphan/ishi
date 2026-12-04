# Backend recipes. Run `just --list` to see them.

# Run every Rust test. This also regenerates web/src/api/generated/.
test:
    cargo test --workspace

# Run clippy with warnings as errors.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Regenerate the TypeScript API types in web/src/api/generated/.
types:
    cargo test -p hearth-server --test export_ts

# Run fake-teller on :8787 and the server on :8080 against it. Ctrl-C stops both.
dev:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build -p fake-teller -p hearth-server
    trap 'kill 0' EXIT
    FAKE_TELLER_PORT=8787 ./target/debug/fake-teller &
    TELLER_BASE_URL=http://127.0.0.1:8787 DATABASE_PATH="${DATABASE_PATH:-hearth-dev.db}" ./target/debug/hearth-server
