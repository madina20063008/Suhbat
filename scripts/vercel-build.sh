#!/usr/bin/env bash
# Builds the Suhbat website on Vercel.
set -euo pipefail

if [ -z "${SUHBAT_API:-}" ]; then
  echo "Error: set the SUHBAT_API environment variable in Vercel to the server address," >&2
  echo "for example https://suhbat-api.onrender.com" >&2
  exit 1
fi

. "$HOME/.cargo/env"
cd frontend
echo "Building the website for server ${SUHBAT_API}…"
trunk build --release
