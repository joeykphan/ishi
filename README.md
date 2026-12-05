# Ishi

Ishi is a self-hosted budget app for one household. Each person links their own banks through [Teller](https://teller.io). Ishi syncs transactions, categorizes them, and tracks envelope budgets. One Rust binary serves the API and the built frontend, and one SQLite file holds the data.

Ishi runs the budget without daily attention:

- Your rules decide first, then a local classifier that learns from your corrections. Until the classifier has learned enough, the bank's own category fills in, and the transaction says **From bank category**.
- A card payment from checking, or a move between two people's accounts, is a transfer. Ishi pairs the two halves and leaves them out of spending.
- The review queue holds only transactions that none of these can place, such as Venmo payments and checks.
- Suggested budgets and pacing learn only from months that your synced history fully covers. A category is at risk only when it is on course to overspend by at least $10 and 5% of its budget.

[DESIGN.md](DESIGN.md) describes the data model and the HTTP API.

## Prerequisites

Install these tools. Files in the repository pin the Rust, Node.js, and pnpm versions, and CI reads the same files.

- Rust 1.96.1, through [rustup](https://rustup.rs). `rust-toolchain.toml` pins it, and rustup installs it on first use.
- Node.js 26.14.0. `web/.node-version` pins it.
- pnpm 12.25.1. `packageManager` in `web/package.json` pins it.
- [just](https://github.com/casey/just) 1.59
- `sqlite3`, to back up the database
- Docker, to build the images and to run the CI checks locally

## Run it locally

Install the frontend packages once:

```sh
pnpm --dir web install
```

Start the app:

```sh
just dev
```

`just dev` starts three processes, and Ctrl-C stops all of them:

- fake-teller on `127.0.0.1:8787`. It serves fixture banks in place of the Teller API.
- the server on `127.0.0.1:8080`, with its data in `ishi-dev.db`.
- Vite on `http://localhost:5173`. It proxies `/api` to the server.

Open `http://localhost:5173` and create your household. On **Accounts**, select **Link account** to link the fixture bank for `token_alex`, then select **Sync now**. To link the other fixture bank, start with `FAKE_TELLER_TOKEN=token_sam just dev`. With both banks linked, the monthly transfer from Alex to Sam shows up as a pair of transfers. The [fake-teller README](crates/fake-teller/README.md) lists the fixture tokens and the admin endpoints that add transactions.

## Run the tests

Run the Rust tests:

```sh
just test
```

`just test` also regenerates the TypeScript API types in `web/src/api/generated/`.

Run the frontend checks:

```sh
cd web
pnpm typecheck
pnpm lint
pnpm test --run
```

Run the end-to-end test:

```sh
just e2e
```

`just e2e` builds the release binaries and the frontend. It then starts fake-teller and the server on a temporary database and drives the app in Chromium.

## Run the CI checks locally

GitHub Actions runs `.github/workflows/ci.yml` on each pull request and each push to `main`. These recipes run the same checks through Docker, so you can reproduce a failure without a push:

| Recipe | Check |
|---|---|
| `just ci-lint` | actionlint on the workflows. |
| `just scan` | trivy scan of the repository. It fails on HIGH or CRITICAL findings. |
| `just image dev`, `just image prod` | Build `ishi-dev:local` or `ishi-prod:local` from the Dockerfile. |
| `just scan-image dev`, `just scan-image prod` | trivy scan of the local image. It fails on HIGH or CRITICAL findings. |
| `just coverage` | Rust and web coverage. It fails under the thresholds. |

The Rust threshold is `fail-under-lines` in `Cargo.toml`. The web threshold is `coverage.thresholds` in `web/vite.config.ts`. Each threshold is the coverage measured when it was set, rounded down.

## Get Teller credentials

Ishi needs a Teller application id for Teller Connect. Outside the sandbox, the server also needs a client certificate for mutual TLS.

1. Sign up at [teller.io](https://teller.io) and open the Teller dashboard.
2. Copy the application id from the **Application** page. The id starts with `app_`.
3. On the **Certificates** page, create a certificate. Teller downloads a zip file with `certificate.pem` and `private_key.pem`.
4. Store both files outside the repository, for example in `~/.config/ishi/`. Make the private key readable only by you:

	```sh
	chmod 600 ~/.config/ishi/private_key.pem
	```

The sandbox environment returns test banks and does not need the certificate. The `development` and `production` environments connect real banks and need it.

## Run it on a home machine

### Build

Create `web/.env.local` with your Teller settings. Vite reads them at build time:

```sh
VITE_TELLER_APP_ID=app_xxxxxxxxxxxxxxxxxxxxx
VITE_TELLER_ENV=development
```

Build the server and the frontend:

```sh
cargo build --release
cd web && pnpm build
```

The server binary is `target/release/ishi-server`. The frontend is in `web/dist`.

### Configure

The server reads these environment variables:

| Variable | Default | Meaning |
|---|---|---|
| `BIND_ADDR` | `127.0.0.1:8080` | Address and port to listen on. |
| `DATABASE_PATH` | `ishi.db` | SQLite file. The server creates it on first start. |
| `WEB_DIST` | `web/dist` | Built frontend. Use an absolute path. |
| `TELLER_BASE_URL` | `https://api.teller.io` | Teller API. Tests point it at fake-teller. |
| `TELLER_CERT_PATH` | none | Teller certificate. Set it together with `TELLER_KEY_PATH`. |
| `TELLER_KEY_PATH` | none | Teller private key. |
| `SYNC_INTERVAL_MINUTES` | `60` | Minutes between background syncs. `0` turns them off. |

### Start at login with launchd

On macOS, save this file as `~/Library/LaunchAgents/com.ishi.server.plist`. Replace `/Users/you` with your home directory and the paths with your own:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>com.ishi.server</string>
	<key>ProgramArguments</key>
	<array>
		<string>/Users/you/ishi/target/release/ishi-server</string>
	</array>
	<key>EnvironmentVariables</key>
	<dict>
		<key>BIND_ADDR</key>
		<string>127.0.0.1:8080</string>
		<key>DATABASE_PATH</key>
		<string>/Users/you/.local/share/ishi/ishi.db</string>
		<key>WEB_DIST</key>
		<string>/Users/you/ishi/web/dist</string>
		<key>TELLER_CERT_PATH</key>
		<string>/Users/you/.config/ishi/certificate.pem</string>
		<key>TELLER_KEY_PATH</key>
		<string>/Users/you/.config/ishi/private_key.pem</string>
	</dict>
	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<true/>
	<key>StandardOutPath</key>
	<string>/Users/you/.local/share/ishi/ishi.log</string>
	<key>StandardErrorPath</key>
	<string>/Users/you/.local/share/ishi/ishi.log</string>
</dict>
</plist>
```

Create the data directory, check the file, and load it:

```sh
mkdir -p ~/.local/share/ishi
plutil -lint ~/Library/LaunchAgents/com.ishi.server.plist
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.ishi.server.plist
```

Check that the server answers:

```sh
curl http://127.0.0.1:8080/api/me
```

Before your household exists, the response is a `setup_required` error.

To stop the server, unload the agent:

```sh
launchctl bootout gui/$(id -u)/com.ishi.server
```

launchd sends SIGTERM. The server finishes the requests in progress and waits up to 5 seconds for a running sync. A sync that is still running then is recorded as `interrupted`, and the next sync fetches its transactions again. Ctrl-C does the same when you run the server in a terminal. Logs have no color codes when they go to a file.

After you rebuild, unload and load the agent again.

### Reach it over Tailscale

Keep `BIND_ADDR` on `127.0.0.1` and let Tailscale serve the app over HTTPS on your tailnet.

1. In the Tailscale admin console, turn on MagicDNS and HTTPS certificates.
2. On the home machine, run:

	```sh
	tailscale serve --bg 8080
	```

3. Open `https://<machine-name>.<tailnet-name>.ts.net` from any device on your tailnet.

Only devices on your tailnet can reach the app.

## Run it in Docker

Each push to `main` publishes two images to GHCR:

- `ghcr.io/joeykphan/ishi-prod` holds the server and the frontend. Its tags are `main` and `sha-<commit>`. A release adds the version and `latest`.
- `ghcr.io/joeykphan/ishi-dev` is a demo. It adds fake-teller and the fake Teller Connect, so it needs no Teller account. Its tags are `main` and `sha-<commit>`.

Both images run as uid 65532, listen on `0.0.0.0:8080`, and keep the database at `/data/ishi.db` in the `/data` volume.

To try the demo, run it and open `http://localhost:8080`:

```sh
docker run --rm -p 8080:8080 ghcr.io/joeykphan/ishi-dev:main
```

**Link account** links the `token_alex` fixture bank.

To run the app, keep the data in a named volume:

```sh
docker run -d --name ishi -p 127.0.0.1:8080:8080 -v ishi-data:/data ghcr.io/joeykphan/ishi-prod:latest
```

Mount the Teller certificate and key read-only, make them readable by uid 65532, and set `TELLER_CERT_PATH` and `TELLER_KEY_PATH` to their paths in the container.

The frontend reads the Teller application id when it is built. Set the repository variables `TELLER_APP_ID` and `TELLER_ENV` before CI builds the prod image. `TELLER_ENV` defaults to `development`. To build the image yourself, pass them as build arguments:

```sh
docker build --target prod --build-arg VITE_TELLER_APP_ID=app_xxxxxxxxxxxxxxxxxxxxx -t ishi-prod .
```

## Release a version

Push a tag such as `v1.2.0`. `.github/workflows/release.yml` builds and scans the prod image, tags it `1.2.0`, `1.2`, `1`, and `latest`, and creates a GitHub Release. The release notes give the image by digest, and the release has a CycloneDX SBOM of the image attached. A prerelease tag such as `v1.2.0-rc.1` does not move `latest`.

## Back up the database

All data lives in the file at `DATABASE_PATH`. Copy it with the SQLite backup command, which is safe while the server runs:

```sh
sqlite3 ~/.local/share/ishi/ishi.db ".backup 'ishi-$(date +%F).db'"
```

To restore, stop the server, replace the database file with the backup, and start the server again.
