#!/usr/bin/env bash
# Builds the Suhbat website on Vercel (after scripts/vercel-install.sh).
set -euo pipefail

# Server address the website talks to. Set SUHBAT_API in Vercel's project
# settings to point at a different server.
export SUHBAT_API="${SUHBAT_API:-https://suhbat-api.onrender.com}"

. "$PWD/.vercel-tools/env"
cd frontend
echo "Building the website for server ${SUHBAT_API}…"
trunk build --release
