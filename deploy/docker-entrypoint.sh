#!/bin/sh
# Runs inside the container. Migrations are idempotent; the server and worker share the
# same volume, so the first container to start applies the schema.
set -eu

if [ "${1:-}" = "init" ]; then
  shift
  exec lectern init "$@"
fi

db="${LECTERN_DB:-/srv/lectern/db/lectern.sqlite}"
if [ ! -f "$db" ]; then
  echo "lectern: no database at $db, applying migrations" >&2
  lectern migrate
fi

exec lectern "$@"
