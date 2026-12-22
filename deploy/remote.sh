#!/bin/sh
# Lets one SSH key look after the relay from another computer, and do nothing
# else on this machine.
#   sudo ./remote.sh allow "ssh-ed25519 AAAA..."   (replaces an earlier key)
#   sudo ./remote.sh revoke
set -eu
[ "$(id -u)" = 0 ] || { echo "Run this with sudo." >&2; exit 1; }
installed=/usr/local/sbin/brigantine-remote
tag=brigantine-remote

keys_file() {
    user=${SUDO_USER:?run this with sudo from your own account}
    home=$(getent passwd "$user" | cut -d: -f6)
    keys=$home/.ssh/authorized_keys
}

drop_key() {
    [ -f "$keys" ] || return 0
    # Written in place, so the file keeps its owner and mode.
    rest=$(grep -v " $tag\$" "$keys" || true)
    printf '%s\n' "$rest" > "$keys"
}

case "${1:-}" in
allow)
    key=$(printf '%s' "${2:?give the public key in quotes}" | awk 'NR == 1 { print $1, $2 }')
    printf '%s\n' "$key" | grep -Eqx 'ssh-ed25519 [A-Za-z0-9+/=]+' || { echo "That isn't an ed25519 public key." >&2; exit 1; }
    keys_file
    dir=$(cd "$(dirname "$0")" && pwd)
    # A copy only root can change, so the key's limits can't be edited.
    install -o root -g root -m 755 "$0" "$installed"
    install -d -o "$user" -g "$(id -gn "$user")" -m 700 "$home/.ssh"
    [ -f "$keys" ] || install -o "$user" -g "$(id -gn "$user")" -m 600 /dev/null "$keys"
    drop_key
    printf 'restrict,command="sudo %s run %s \\"$SSH_ORIGINAL_COMMAND\\"" %s %s\n' "$installed" "$dir" "$key" "$tag" >> "$keys"
    echo "Allowed. Sign in as: $user"
    echo "This machine's key: $(cut -d' ' -f1,2 /etc/ssh/ssh_host_ed25519_key.pub)"
    ;;
revoke)
    keys_file
    drop_key
    echo "Revoked."
    ;;
run)
    cd "$2"
    case "${3:-}" in
    status)
        docker compose ps --format '{{.Name}}: {{.Status}}'
        docker stats --no-stream --format '{{.Name}}: {{.MemUsage}}'
        free -m
        df -h /
        docker compose images relay
        ;;
    stats) docker compose exec -T relay entrypoint.sh stats ;;
    # Setup links and player links end in a secret.
    logs) docker compose logs --no-color --tail 200 relay 2>&1 | sed -E 's/#[^[:space:]]+/#.../g' ;;
    update)
        docker compose pull -q relay
        docker compose up -d relay
        docker image prune -f
        ;;
    backup) ./backup.sh ;;
    *) echo "Allowed: status, stats, logs, update, backup" >&2; exit 2 ;;
    esac
    ;;
*) echo "Usage: sudo ./remote.sh allow \"PUBLIC KEY\" | revoke" >&2; exit 2 ;;
esac
