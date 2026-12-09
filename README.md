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
- ansible-core 2.22 and ansible-lint, to deploy to a Mac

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

## Deploy to a Mac

`deploy/ansible` runs the prod image on an Intel Mac with [colima](https://github.com/abiosoft/colima) and serves it over HTTPS on your tailnet. The Mac opens no port to the internet. The playbook has two plays:

- `setup` runs once from your laptop and needs sudo on the Mac. You can run it again at any time.
- `app` deploys one image tag. GitHub Actions runs it for each release, and you can run it from your laptop.

You need an Intel Mac with macOS 13 or later and [Homebrew](https://brew.sh) in `/usr/local`. Your laptop needs ansible-core 2.22, ansible-lint, and just. The examples use the Mac `obsidian` and the user `joeyphan`. Replace them with your own.

### Prepare the Mac

1. On the Mac, open **System Settings** > **General** > **Sharing** and turn on **Remote Login**.
2. From your laptop, copy your SSH key to the Mac:

	```sh
	ssh-copy-id joeyphan@obsidian.local
	```

3. If `/usr/local/bin/brew` does not exist on the Mac, install Homebrew from [brew.sh](https://brew.sh) as `joeyphan`.

### Prepare the tailnet

1. In the [Tailscale admin console](https://login.tailscale.com/admin), open **DNS**. Turn on **MagicDNS** and **HTTPS Certificates**.
2. Open **Access controls** and edit the policy file. This policy lets your own devices reach everything, and lets `tag:ci` reach only port 22 on devices tagged `tag:ishi-server`:

	```json
	{
		"tagOwners": {
			"tag:ci": ["autogroup:admin"],
			"tag:ishi-server": ["autogroup:admin"],
		},
		"grants": [
			{"src": ["autogroup:member"], "dst": ["*"], "ip": ["*"]},
			{"src": ["tag:ci"], "dst": ["tag:ishi-server"], "ip": ["tcp:22"]},
		],
	}
	```

	The first grant replaces the default rule that allows all traffic. If your policy already has other rules, merge the two grants and the tag owners into it instead.

3. Open **Settings** > **Keys** and generate an auth key with the tag `tag:ishi-server`. Setup uses it once to add the Mac to the tailnet. A tagged device has no key expiry.
4. Open **Settings** > **OAuth clients** and generate a client with write access to **Auth Keys** and the tag `tag:ci`. Save the client ID and the secret for GitHub.

### Run setup

Run setup from the repository on your laptop. It asks for the Mac's sudo password:

```sh
TS_AUTHKEY=tskey-auth-xxxxx just deploy-setup host=obsidian user=joeyphan
```

Without `TS_AUTHKEY`, setup asks for the auth key when the Mac is not on the tailnet yet. To copy the Teller certificate and key to the Mac, add both paths:

```sh
just deploy-setup host=obsidian user=joeyphan -e teller_cert_src=~/.config/ishi/certificate.pem -e teller_key_src=~/.config/ishi/private_key.pem
```

The first run takes several minutes because colima downloads its VM image. When setup finishes, the Mac has these:

- colima with 2 CPUs, 2 GiB of memory, and a 20 GiB disk. The LaunchDaemon `com.ishi.colima` starts it at boot, before anyone logs in.
- Tailscale under the name `ishi`, serving `https://ishi.<tailnet>.ts.net` from `127.0.0.1:8080`.
- No sleep on AC power.
- `~/ishi`, with `secrets`, `backups`, and `logs` readable only by `joeyphan`.
- The LaunchDaemon `com.ishi.backup`, which runs `~/ishi/backup.sh` at 03:30 and keeps 14 backups.

To deploy from your laptop, copy `deploy/ansible/inventory.example.yml` to `deploy/ansible/inventory.yml`, set the host and user, and run `just deploy version=1.2.0`. `just deploy-check` lints the playbook, and `just deploy-smoke` runs the app play, a backup, a restore, and a rollback against the Docker on your laptop.

### Connect GitHub Actions

1. Create an SSH key for GitHub Actions and allow it on the Mac:

	```sh
	ssh-keygen -t ed25519 -N '' -C ishi-deploy -f ~/.ssh/ishi_deploy
	ssh-copy-id -i ~/.ssh/ishi_deploy.pub joeyphan@obsidian.local
	```

2. In the repository settings on GitHub, open **Environments** and create the environment `production`. To approve each deploy, add yourself under **Required reviewers**.
3. Add the secrets and variables to `production`. Replace `<tailnet>` with your tailnet name from the **DNS** page:

	```sh
	gh secret set TS_OAUTH_CLIENT_ID --env production
	gh secret set TS_OAUTH_SECRET --env production
	gh secret set DEPLOY_SSH_KEY --env production < ~/.ssh/ishi_deploy
	ssh-keyscan ishi.<tailnet>.ts.net | gh secret set DEPLOY_KNOWN_HOSTS --env production
	gh variable set DEPLOY_HOST --env production --body ishi.<tailnet>.ts.net
	gh variable set DEPLOY_USER --env production --body joeyphan
	```

	Run `ssh-keyscan` from a device on your tailnet. `DEPLOY_HOST` must be the same name that you scanned.

The `production` environment then holds these values:

| Name | Kind | Value |
|---|---|---|
| `TS_OAUTH_CLIENT_ID` | secret | The OAuth client ID. |
| `TS_OAUTH_SECRET` | secret | The OAuth client secret. |
| `DEPLOY_SSH_KEY` | secret | The private key `~/.ssh/ishi_deploy`. |
| `DEPLOY_KNOWN_HOSTS` | secret | The Mac's host keys, from `ssh-keyscan`. |
| `DEPLOY_HOST` | variable | The Mac's MagicDNS name, such as `ishi.<tailnet>.ts.net`. |
| `DEPLOY_USER` | variable | The Mac user that ran setup. |

### Release the first version

Push a release tag:

```sh
git tag v1.0.0
git push origin v1.0.0
```

`.github/workflows/release.yml` builds the image and creates the release. It then calls `.github/workflows/deploy.yml`, which joins the tailnet as `tag:ci`, connects to `DEPLOY_HOST` over SSH, and runs the `app` play. The play backs up the database if one exists, starts the new image, waits for `/api/me` to answer, and writes the version to `~/ishi/VERSION`. A prerelease tag such as `v1.1.0-rc.1` does not deploy.

Open `https://ishi.<tailnet>.ts.net` from a device on your tailnet.

### Roll back

Deploy the previous release:

```sh
gh workflow run deploy.yml -f version=1.0.0
```

**Actions** > **Deploy** > **Run workflow** does the same, and so does `just deploy version=1.0.0` from your laptop.

If the newer release changed the database schema, the older server stops at startup and the deploy fails. To recover, follow these steps:

1. On the Mac, find the newest backup in `~/ishi/backups` from before the upgrade. Each deploy that changes the image takes one.
2. Restore that backup, as in [Restore a backup on the Mac](#restore-a-backup-on-the-mac).
3. Run the rollback deploy again, so that `~/ishi/VERSION` names the older release.

### Restore a backup on the Mac

Backups are in `~/ishi/backups`, named by their UTC time. On the Mac, run `restore.sh` with one of them:

```sh
~/ishi/restore.sh ~/ishi/backups/ishi-20261206T033000Z.db
```

`restore.sh` checks the backup with `PRAGMA integrity_check` before it stops the server. It keeps the replaced database in the volume as `ishi.db.pre-restore`, and then starts the server again.

### Limitations

- A MacBook sleeps when you close its lid, unless it has an external display and power connected. Setup cannot prevent that. Leave the lid open.
- Most MacBooks have no `autorestart` setting in `pmset`. After the battery runs out, the Mac stays off until you press the power button. Setup prints a message when this applies.
- The image is `linux/amd64` only, so setup stops on an Apple silicon Mac.

## Release a version

Push a tag such as `v1.2.0`. `.github/workflows/release.yml` builds and scans the prod image, tags it `1.2.0`, `1.2`, `1`, and `latest`, and creates a GitHub Release. The release notes give the image by digest, and the release has a CycloneDX SBOM of the image attached. A prerelease tag such as `v1.2.0-rc.1` does not move `latest`. A release without a prerelease suffix also deploys to the Mac, as described in [Deploy to a Mac](#deploy-to-a-mac).

## Back up the database

All data lives in the file at `DATABASE_PATH`. Copy it with the SQLite backup command, which is safe while the server runs:

```sh
sqlite3 ~/.local/share/ishi/ishi.db ".backup 'ishi-$(date +%F).db'"
```

To restore, stop the server, replace the database file with the backup, and start the server again.
