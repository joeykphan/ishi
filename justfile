# Ishi recipes. Run `just --list` to see them.

trivy_image := `sed -n 's/.*\(aquasec\/trivy:[0-9.]*\).*/\1/p' .github/actions/trivy/action.yml`
trivy := "docker run --rm -e TRIVY_NO_PROGRESS=true -v /var/run/docker.sock:/var/run/docker.sock -v ishi-trivy-cache:/root/.cache/trivy -v " + justfile_directory() + ":/src -w /src " + trivy_image

# Run every Rust test. This also regenerates web/src/api/generated/.
test:
    cargo test --workspace

# Run clippy with warnings as errors.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Regenerate the TypeScript API types in web/src/api/generated/.
types:
    cargo test -p ishi-server --test export_ts

# Run fake-teller, the server against it, and Vite with fake Teller Connect. Ctrl-C stops all three.
dev:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build -p fake-teller -p ishi-server
    [ -d web/node_modules ] || pnpm --dir web install
    trap 'kill 0' EXIT
    export BIND_ADDR="${BIND_ADDR:-127.0.0.1:8080}"
    FAKE_TELLER_PORT=8787 ./target/debug/fake-teller &
    TELLER_BASE_URL=http://127.0.0.1:8787 DATABASE_PATH="${DATABASE_PATH:-ishi-dev.db}" ./target/debug/ishi-server &
    VITE_TELLER_CONNECT=fake VITE_FAKE_TELLER_TOKEN="${FAKE_TELLER_TOKEN:-token_alex}" pnpm --dir web dev &
    wait

# Build the release binaries and the frontend, then drive the real app in Chromium against fake-teller.
e2e:
    pnpm --dir web install --frozen-lockfile
    pnpm --dir web exec playwright install chromium
    pnpm --dir web e2e

# Lint the GitHub Actions workflows with actionlint.
ci-lint:
    docker run --rm -v "{{justfile_directory()}}:/repo" -w /repo rhysd/actionlint:1.7.12

# Scan the repository with trivy like CI does, and fail on HIGH or CRITICAL findings.
scan:
    {{trivy}} fs --scanners vuln,secret,misconfig --skip-dirs web/node_modules,target --severity HIGH,CRITICAL --exit-code 1 .

# Build a Dockerfile target, dev or prod, as ishi-<target>:local. `just image dev` and `just image target=dev` both work.
image target="prod":
    docker build --target {{trim_start_match(target, "target=")}} \
        --build-arg RUST_VERSION="$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)" \
        --build-arg NODE_VERSION="$(cat web/.node-version)" \
        -t ishi-{{trim_start_match(target, "target=")}}:local .

# Scan ishi-<target>:local with trivy like CI does, and fail on HIGH or CRITICAL findings.
scan-image target="prod":
    {{trivy}} image --scanners vuln,secret --severity HIGH,CRITICAL --exit-code 1 ishi-{{trim_start_match(target, "target=")}}:local

# Measure Rust and web coverage, write cobertura reports, and fail under the CI thresholds.
coverage:
    cargo llvm-cov clean --workspace
    cargo llvm-cov nextest --workspace --all-features --no-report
    cargo llvm-cov report --cobertura --output-path target/llvm-cov-target/cobertura.xml
    cargo llvm-cov report --summary-only --fail-under-lines "$(sed -n 's/^fail-under-lines = //p' Cargo.toml)"
    pnpm --dir web coverage

# Lint the Ansible playbook in deploy/ansible and check its syntax.
deploy-check: _deploy-collections
    cd deploy/ansible && ansible-lint --profile production site.yml
    cd deploy/ansible && ansible-playbook -i inventory.example.yml --syntax-check site.yml

# Set up the Mac once over SSH. Prompts for its sudo password. Extra arguments go to ansible-playbook.
deploy-setup host user *args: _deploy-collections
    #!/usr/bin/env bash
    set -euo pipefail
    cd deploy/ansible
    inventory=$(mktemp)
    trap 'rm -f "$inventory"' EXIT
    printf '[ishi]\n%s ansible_user=%s\n' '{{trim_start_match(host, "host=")}}' '{{trim_start_match(user, "user=")}}' > "$inventory"
    ansible-playbook -i "$inventory" site.yml --tags setup --ask-become-pass {{args}}

# Deploy an image tag, such as 1.2.0, to the Mac in deploy/ansible/inventory.yml. Deploy an older tag to roll back.
deploy version: _deploy-collections
    #!/usr/bin/env bash
    set -euo pipefail
    cd deploy/ansible
    [ -f inventory.yml ] || { echo "Copy deploy/ansible/inventory.example.yml to inventory.yml and set the Mac's host and user." >&2; exit 1; }
    ansible-playbook site.yml --tags app -e ishi_version='{{trim_start_match(trim_start_match(version, "version="), "v")}}'

# Run the app play, backup, restore, and a rollback against this machine's Docker, then clean up.
deploy-smoke: _deploy-collections
    deploy/ansible/smoke.sh

_deploy-collections:
    cd deploy/ansible && ansible-galaxy collection install -r requirements.yml -p collections >/dev/null
