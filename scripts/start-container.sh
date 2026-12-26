#!/bin/sh
set -eu

mkdir -p storage/app storage/logs

if [ ! -d "node_modules" ]; then
    npm install
fi

# The server reads the built pages' manifest when it starts
if [ ! -f "public/build/manifest.json" ]; then
    npm run build
fi

cargo run --quiet -- migrate --force

exec "$@"
