#!/usr/bin/env bash
# Daily SQLite backup. Install as root cron job; see deploy/README.md.
set -euo pipefail

DB=/var/lib/my-notes/my-notes.db
DEST=/var/backups/my-notes
KEEP_DAYS=14

umask 077
mkdir -p "$DEST"

stamp=$(date +%Y%m%d-%H%M%S)
sqlite3 "$DB" ".backup '$DEST/my-notes-$stamp.db'"
sqlite3 "$DEST/my-notes-$stamp.db" "PRAGMA quick_check;" | grep -qx ok
gzip -f "$DEST/my-notes-$stamp.db"

find "$DEST" -maxdepth 1 -name 'my-notes-*.db.gz' -mtime +"$KEEP_DAYS" -delete

# The vault key is NOT included on purpose. Copy it separately to offline or
# encrypted storage; a backup without the key cannot restore vault secrets.
