#!/bin/sh
# Puts a backup back: a .tar.gz from backup.sh, or a relay.sqlite copied
# from another machine. Replaces this relay's history and settings.
#   sudo ./restore.sh FILE
set -eu
file=$(realpath "${1:?usage: restore.sh FILE}")
[ -r "$file" ] || { echo "Can't read $file" >&2; exit 1; }
cd "$(dirname "$0")"
# Runs in the relay's own container, so the files get the right owner.
in_relay() { docker compose run --rm -T --no-deps --entrypoint sh relay -euc "umask 077; $1"; }

docker compose stop relay
# The new one is written in full before the old one goes, which is kept.
swap='[ ! -f relay.sqlite ] || mv relay.sqlite before-restore.sqlite; rm -f relay.sqlite-wal relay.sqlite-shm; mv restore.sqlite relay.sqlite'
case "$file" in
*.tar.gz)
    in_relay "cd /data && rm -rf restore && mkdir restore && tar -xzf - -C restore
        mv restore/backups/relay-*.sqlite restore.sqlite
        for d in custom_worlds Players; do mkdir -p \$d; cp -R restore/\$d/. \$d/; done
        rm -rf restore; $swap" < "$file"
    ;;
*.sqlite)
    in_relay "cd /data && cat > restore.sqlite; $swap" < "$file"
    ;;
*)
    echo "Expected a .tar.gz or .sqlite file" >&2
    exit 1
    ;;
esac
docker compose up -d
echo "Restored $(basename "$file")"
