# Hearth

Hearth is a self-hosted budget app for one household. Each person links their own banks through [Teller](https://teller.io). Hearth syncs transactions, categorizes them, and tracks envelope budgets. One Rust binary serves the API and the built frontend, and one SQLite file holds the data.

Hearth runs the budget without daily attention:

- Your rules decide first, then a local classifier that learns from your corrections. Until the classifier has learned enough, the bank's own category fills in, and the transaction says **From bank category**.
- A card payment from checking, or a move between two people's accounts, is a transfer. Hearth pairs the two halves and leaves them out of spending.
- The review queue holds only transactions that none of these can place, such as Venmo payments and checks.
- Suggested budgets and pacing learn only from months that your synced history fully covers. A category is at risk only when it is on course to overspend by at least $10 and 5% of its budget.

[DESIGN.md](DESIGN.md) describes the data model and the HTTP API.

## Prerequisites

Install these tools. The versions are the ones the tests last ran with.

- Rust 1.96, through [rustup](https://rustup.rs)
- Node.js 26
- pnpm 12
- [just](https://github.com/casey/just) 1.59
- `sqlite3`, to back up the database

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
- the server on `127.0.0.1:8080`, with its data in `hearth-dev.db`.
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

## Get Teller credentials

Hearth needs a Teller application id for Teller Connect. Outside the sandbox, the server also needs a client certificate for mutual TLS.

1. Sign up at [teller.io](https://teller.io) and open the Teller dashboard.
2. Copy the application id from the **Application** page. The id starts with `app_`.
3. On the **Certificates** page, create a certificate. Teller downloads a zip file with `certificate.pem` and `private_key.pem`.
4. Store both files outside the repository, for example in `~/.config/hearth/`. Make the private key readable only by you:

	```sh
	chmod 600 ~/.config/hearth/private_key.pem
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

The server binary is `target/release/hearth-server`. The frontend is in `web/dist`.

### Configure

The server reads these environment variables:

| Variable | Default | Meaning |
|---|---|---|
| `BIND_ADDR` | `127.0.0.1:8080` | Address and port to listen on. |
| `DATABASE_PATH` | `hearth.db` | SQLite file. The server creates it on first start. |
| `WEB_DIST` | `web/dist` | Built frontend. Use an absolute path. |
| `TELLER_BASE_URL` | `https://api.teller.io` | Teller API. Tests point it at fake-teller. |
| `TELLER_CERT_PATH` | none | Teller certificate. Set it together with `TELLER_KEY_PATH`. |
| `TELLER_KEY_PATH` | none | Teller private key. |
| `SYNC_INTERVAL_MINUTES` | `60` | Minutes between background syncs. `0` turns them off. |

### Start at login with launchd

On macOS, save this file as `~/Library/LaunchAgents/com.hearth.server.plist`. Replace `/Users/you` with your home directory and the paths with your own:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>com.hearth.server</string>
	<key>ProgramArguments</key>
	<array>
		<string>/Users/you/hearth/target/release/hearth-server</string>
	</array>
	<key>EnvironmentVariables</key>
	<dict>
		<key>BIND_ADDR</key>
		<string>127.0.0.1:8080</string>
		<key>DATABASE_PATH</key>
		<string>/Users/you/.local/share/hearth/hearth.db</string>
		<key>WEB_DIST</key>
		<string>/Users/you/hearth/web/dist</string>
		<key>TELLER_CERT_PATH</key>
		<string>/Users/you/.config/hearth/certificate.pem</string>
		<key>TELLER_KEY_PATH</key>
		<string>/Users/you/.config/hearth/private_key.pem</string>
	</dict>
	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<true/>
	<key>StandardOutPath</key>
	<string>/Users/you/.local/share/hearth/hearth.log</string>
	<key>StandardErrorPath</key>
	<string>/Users/you/.local/share/hearth/hearth.log</string>
</dict>
</plist>
```

Create the data directory, check the file, and load it:

```sh
mkdir -p ~/.local/share/hearth
plutil -lint ~/Library/LaunchAgents/com.hearth.server.plist
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.hearth.server.plist
```

Check that the server answers:

```sh
curl http://127.0.0.1:8080/api/me
```

Before your household exists, the response is a `setup_required` error.

To stop the server, unload the agent:

```sh
launchctl bootout gui/$(id -u)/com.hearth.server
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

## Back up the database

All data lives in the file at `DATABASE_PATH`. Copy it with the SQLite backup command, which is safe while the server runs:

```sh
sqlite3 ~/.local/share/hearth/hearth.db ".backup 'hearth-$(date +%F).db'"
```

To restore, stop the server, replace the database file with the backup, and start the server again.
