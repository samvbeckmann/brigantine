#!/bin/sh
# Prepares a new Debian machine: swap, Docker, and a nightly backup.
# Safe to run again. Run as: sudo ./setup.sh
set -eu
[ "$(id -u)" = 0 ] || { echo "Run this with sudo." >&2; exit 1; }
dir=$(cd "$(dirname "$0")" && pwd)

if [ ! -f /swapfile ]; then
    fallocate -l 2G /swapfile
    chmod 600 /swapfile
    mkswap /swapfile
    echo '/swapfile none swap sw 0 0' >> /etc/fstab
fi
swapon --show=NAME --noheadings | grep -qx /swapfile || swapon /swapfile

if ! command -v docker > /dev/null; then
    # Docker's own packages; Debian's have no Compose plugin.
    . /etc/os-release
    apt-get update
    apt-get install -y ca-certificates curl
    install -d -m 755 /etc/apt/keyrings
    curl -fsSL "https://download.docker.com/linux/$ID/gpg" -o /etc/apt/keyrings/docker.asc
    echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/$ID $VERSION_CODENAME stable" \
        > /etc/apt/sources.list.d/docker.list
    apt-get update
    apt-get install -y docker-ce docker-ce-cli containerd.io docker-compose-plugin
fi

chmod +x "$dir/backup.sh" "$dir/restore.sh"
cat > /etc/systemd/system/brigantine-backup.service <<UNIT
[Unit]
Description=Back up the Brigantine Relay
[Service]
Type=oneshot
ExecStart="$dir/backup.sh"
UNIT
cat > /etc/systemd/system/brigantine-backup.timer <<UNIT
[Unit]
Description=Back up the Brigantine Relay nightly
[Timer]
OnCalendar=*-*-* 10:00:00 UTC
Persistent=true
[Install]
WantedBy=timers.target
UNIT
systemctl daemon-reload
systemctl enable --now brigantine-backup.timer
[ -f "$dir/.env" ] || { cp "$dir/env.example" "$dir/.env"; chmod 600 "$dir/.env"; }
echo "Ready. Fill in $dir/.env, then run: sudo docker compose up -d"
