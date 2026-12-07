#!/bin/sh
# Runs one verified backup into /var/backups/lectern/<UTC timestamp> and prunes expired
# copies. Installed by scripts/install.sh and invoked by lectern-backup.service.
set -eu

root="${LECTERN_STORAGE_ROOT:-/srv/lectern}"
db="${LECTERN_DB:-$root/db/lectern.sqlite}"
backup_root="${LECTERN_BACKUP_DIR:-/var/backups/lectern}"
keep_days="${LECTERN_BACKUP_KEEP_DAYS:-14}"
stamp="$(date -u +%Y-%m-%dT%H%M%SZ)"
target="$backup_root/$stamp"

mkdir -p "$target"
# The manifest is written last by `lectern backup`; a failed run leaves no manifest and is
# pruned by the next run's age check only after the retention window.
LECTERN_DB="$db" LECTERN_STORAGE_ROOT="$root" /usr/local/bin/lectern backup --to "$target"

find "$backup_root" -mindepth 1 -maxdepth 1 -type d -mtime "+$keep_days" -exec rm -rf -- {} +
printf 'backup: %s\n' "$target"
