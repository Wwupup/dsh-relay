#!/usr/bin/env bash
# First install only. Run as the SSH user, not root, in a private directory.
set -euo pipefail
umask 077
cd -- "$(dirname -- "$0")"
if (( EUID == 0 || $# < 2 )); then
    echo 'Run as the SSH user: ./setup.sh 203.0.113.10 home:8080 [work:8081 ...]' >&2
    exit 2
fi
[[ -x ./relay-server && -f ./dsh-relay.service ]] || { echo 'Missing binary or unit.' >&2; exit 1; }
command -v caddy >/dev/null
sudo -v
for path in /usr/local/bin/relay-server /var/lib/dsh-relay /etc/systemd/system/dsh-relay.service /etc/caddy/dsh-relay.caddy; do
    if sudo test -e "$path"; then echo "Refusing to replace $path" >&2; exit 1; fi
done
if getent passwd dsh-relay >/dev/null || getent group dsh-relay >/dev/null; then
    echo 'User/group dsh-relay already exists; install manually.' >&2; exit 1
fi
./relay-server provision "$@"
caddy validate --adapter caddyfile --config Caddyfile.relay
sudo useradd --system --user-group --home-dir /var/lib/dsh-relay --shell /usr/sbin/nologin dsh-relay
sudo install -d -m 700 -o dsh-relay -g dsh-relay /var/lib/dsh-relay
sudo install -m 600 -o dsh-relay -g dsh-relay server.toml /var/lib/dsh-relay/server.toml
sudo install -m 755 relay-server /usr/local/bin/relay-server
sudo install -m 644 dsh-relay.service /etc/systemd/system/dsh-relay.service
sudo install -m 644 Caddyfile.relay /etc/caddy/dsh-relay.caddy
sudo systemctl daemon-reload
sudo systemctl enable --now dsh-relay.service
sudo systemctl is-active --quiet dsh-relay.service
# Do not edit or reload any existing public sites automatically.
cat <<'END'
Gateway is listening on loopback. Only for a dedicated fresh IP host:
inspect the generated file, then use it as the full Caddy configuration.

sudo install -m 644 /etc/caddy/dsh-relay.caddy /etc/caddy/Caddyfile
sudo caddy validate --config /etc/caddy/Caddyfile && sudo systemctl reload caddy

Download each agent-DEVICE.toml only to its own device, then remove staging
copies of server.toml and agent configs after backing them up securely.
END
