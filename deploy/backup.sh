#!/bin/sh
# Daily consistent copy of the database, encrypted with AES-256, 30 days kept.
set -eu
: "${BACKUP_PASSPHRASE:?BACKUP_PASSPHRASE is required}"
while true; do
  stamp=$(date +%Y%m%d-%H%M%S)
  sqlite3 /data/argus.db ".backup '/tmp/snapshot.db'"
  openssl enc -aes-256-cbc -pbkdf2 -iter 200000 -salt -pass env:BACKUP_PASSPHRASE -in /tmp/snapshot.db -out "/backups/argus-$stamp.db.enc"
  rm -f /tmp/snapshot.db
  find /backups -name 'argus-*.db.enc' -mtime +30 -delete
  echo "sauvegarde $stamp ok"
  sleep 86400
done
