#!/bin/sh
# Copies the relay's history, settings and uploads to Google Cloud Storage.
# Run nightly by the timer that setup.sh installs. The backup holds the
# Discord webhook and room passwords, so the bucket must be private.
set -eu
cd "$(dirname "$0")"
. ./.env
name="relay-$(date -u +%Y-%m-%d)"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
docker compose exec -T relay entrypoint.sh backup "/data/backups/$name.sqlite"
docker compose exec -T relay tar -czf - -C /data "backups/$name.sqlite" custom_worlds Players > "$out/$name.tar.gz"
if [ -n "${BACKUP_BUCKET:-}" ]; then
    gcloud storage cp --quiet "$out/$name.tar.gz" "gs://$BACKUP_BUCKET/"
fi
# A week of local copies.
docker compose exec -T relay find /data/backups -name 'relay-*.sqlite' -mtime +7 -delete
echo "Backed up $name"
