#!/usr/bin/env bash
# Installs Rust and Trunk on Vercel's build machine.
set -euo pipefail

TRUNK_VERSION=0.22.2

if ! command -v cc >/dev/null 2>&1; then
  echo "Installing a C compiler (needed by Rust build scripts)…"
  dnf install -y gcc >/dev/null 2>&1 || yum install -y gcc >/dev/null 2>&1 || true
fi

if [ ! -x "$HOME/.cargo/bin/cargo" ]; then
  echo "Installing Rust…"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --target wasm32-unknown-unknown
fi
. "$HOME/.cargo/env"
rustup target add wasm32-unknown-unknown

if ! command -v trunk >/dev/null 2>&1; then
  echo "Installing Trunk ${TRUNK_VERSION}…"
  curl -sSfL "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-x86_64-unknown-linux-gnu.tar.gz" \
    | tar -xz -C "$HOME/.cargo/bin"
fi

rustc --version
trunk --version
