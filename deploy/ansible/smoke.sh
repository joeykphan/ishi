#!/usr/bin/env bash
# Runs the app play, backup.sh, and restore.sh against this machine's Docker under a throwaway
# project, volume, port, and directory, then removes them. It installs nothing.
# Usage: smoke.sh [FIRST_VERSION] [ROLLBACK_VERSION]
set -euo pipefail
cd "$(dirname "$0")"

first=${1:-main}
rollback=${2:-sha-519a615}
id=ishi-smoke-$$
work=$(mktemp -d)
home=$work/ishi
port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
docker_bin=$(command -v docker)
docker_host=$(docker context inspect --format '{{.Endpoints.docker.Host}}')
compose_plugin=$(docker info --format '{{range .ClientInfo.Plugins}}{{if eq .Name "compose"}}{{.Path}}{{end}}{{end}}')

# A fresh Docker config skips desktop credential helpers. The images are public.
export DOCKER_CONFIG=$work/docker DOCKER_HOST=$docker_host
mkdir -p "$DOCKER_CONFIG/cli-plugins"
ln -s "$compose_plugin" "$DOCKER_CONFIG/cli-plugins/docker-compose"

cleanup() {
	docker compose --project-name "$id" down --volumes --remove-orphans >/dev/null 2>&1 || true
	docker volume rm "$id-data" >/dev/null 2>&1 || true
	rm -rf "$work"
}
trap cleanup EXIT

vars=(
	-e "ishi_home=$home" -e "ishi_project=$id" -e "ishi_volume=$id-data" -e "ishi_port=$port"
	-e "docker_bin=$docker_bin" -e "docker_host=$docker_host" -e "brew_prefix=$(dirname "$(dirname "$docker_bin")")"
)
deploy() { ansible-playbook -i "$work/inventory" site.yml --tags app -e "ishi_version=$1" "${vars[@]}"; }
api() { curl -sS -b "$work/cookies" -c "$work/cookies" -H 'content-type: application/json' "$@"; }
me() { api "http://127.0.0.1:$port/api/me"; }
users() { sqlite3 "$1" 'SELECT group_concat(name) FROM users'; }
expect() {
	if [ "$2" != "$3" ]; then
		echo "FAIL $1: got '$2', want '$3'" >&2
		exit 1
	fi
	echo "ok   $1"
}

printf '[ishi]\nlocalhost ansible_connection=local\n' > "$work/inventory"
mkdir -p -m 0700 "$home" "$home/secrets" "$home/backups"
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=ishi-smoke \
	-keyout "$home/secrets/teller-key.pem" -out "$home/secrets/teller-cert.pem" 2>/dev/null
chmod 0600 "$home/secrets/"*.pem
for script in backup.sh restore.sh; do
	ansible localhost -c local -m template -a "src=templates/$script.j2 dest=$home/$script mode=0700" \
		-e @group_vars/all.yml "${vars[@]}" >/dev/null
done

deploy "$first"
expect "VERSION after the first deploy" "$(cat "$home/VERSION")" "$first"
expect "Teller files readable by the container" "$(stat -f %Lp "$home/secrets/teller-key.pem")" 444
expect "server starts with no household" "$(me)" '{"error":{"code":"setup_required","message":"no users yet; create the first user"}}'
api -o /dev/null -d '{"name":"Alex","email":"alex@example.com","password":"correct-horse"}' "http://127.0.0.1:$port/api/users"

expect "a second deploy of the same version changes nothing" \
	"$(deploy "$first" | sed -n 's/.*changed=\([0-9]*\).*/\1/p')" 0

for day in $(seq -w 1 15); do touch "$home/backups/ishi-200001${day}T000000Z.db"; done
"$home/backup.sh"
backup=$(ls "$home"/backups/ishi-2*.db | sort | tail -n 1)
expect "backup passes PRAGMA integrity_check" "$(sqlite3 "$backup" 'PRAGMA integrity_check')" ok
expect "backup holds the household" "$(users "$backup")" Alex
expect "backup keeps 14 files" "$(ls "$home"/backups/ishi-*.db | wc -l | tr -d ' ')" 14

api -o /dev/null -d '{"email":"alex@example.com","password":"correct-horse"}' "http://127.0.0.1:$port/api/auth/login"
api -o /dev/null -d '{"name":"Sam","email":"sam@example.com","password":"correct-horse"}' "http://127.0.0.1:$port/api/users"
echo garbage > "$work/garbage.db"
if "$home/restore.sh" "$work/garbage.db" 2>/dev/null; then expect "restore rejects a bad file" accepted rejected; fi
expect "restore rejects a bad file and leaves the server up" "$(api -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/api/users")" 200
"$home/restore.sh" "$backup"
"$home/backup.sh" >/dev/null
expect "restore brings back the backed-up users" "$(users "$(ls "$home"/backups/ishi-2*.db | sort | tail -n 1)")" Alex

newest_backup() { ls "$home"/backups/ishi-2*.db | sort | tail -n 1; }
before_rollback=$(newest_backup)
sleep 1
deploy "$rollback"
expect "VERSION after rollback" "$(cat "$home/VERSION")" "$rollback"
expect "rollback backs up the database first" "$([ "$(newest_backup)" != "$before_rollback" ] && users "$(newest_backup)")" Alex
expect "rollback runs the older image" "$(docker compose --project-name "$id" ps --format '{{.Image}}')" "ghcr.io/joeykphan/ishi-prod:$rollback"
expect "household survives the rollback" "$(me)" '{"error":{"code":"unauthenticated","message":"not logged in"}}'

docker compose --project-name "$id" down
docker compose --project-name "$id" --file "$home/compose.yml" up --detach --wait
for _ in $(seq 30); do me >/dev/null 2>&1 && break; sleep 1; done
expect "household survives down and up" "$(me)" '{"error":{"code":"unauthenticated","message":"not logged in"}}'

echo "smoke passed"
