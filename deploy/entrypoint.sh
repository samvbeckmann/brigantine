#!/bin/sh
# Starts the relay, or runs one of its commands: stats, link, admin, backup.
set -e
umask 077
mkdir -p /data/custom_worlds /data/Players /data/backups
exec brigantine-relay /etc/brigantine/relay.toml "$@"
