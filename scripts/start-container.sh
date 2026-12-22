#!/bin/sh
set -eu

# An empty volume mounted over storage/ hides the folders the app expects
mkdir -p storage/app storage/logs

if [ -z "${DATABASE_URL:-}" ] && [ -n "${DB_URL:-}" ]; then
    export DATABASE_URL="$DB_URL"
fi

if [ "${APP_ENV:-production}" = "local" ]; then
    if [ ! -d "node_modules" ]; then
        npm install
    fi

    application="cargo run --quiet --"
else
    application="app"
fi

# migrate takes no lock: enable this on one container per release only
if [ "${RUN_MIGRATIONS:-true}" = "true" ]; then
    $application migrate --force
fi

exec "$@"
