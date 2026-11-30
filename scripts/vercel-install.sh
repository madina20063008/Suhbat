#!/usr/bin/env bash
# Prepares Vercel's build machine: Rust with the WebAssembly target, and Trunk.
# Tools go into .vercel-tools/, and .vercel-tools/env puts them on PATH for the build step.
set -euo pipefail

TRUNK_VERSION=0.22.2
TOOLS="$PWD/.vercel-tools"
mkdir -p "$TOOLS/bin"
echo "export PATH=\"$TOOLS/bin:\$PATH\"" > "$TOOLS/env"

if ! command -v cc >/dev/null 2>&1; then
  echo "Installing a C compiler (needed by Rust build scripts)…"
  dnf install -y gcc >/dev/null 2>&1 || yum install -y gcc >/dev/null 2>&1 || true
fi

if command -v rustup >/dev/null 2>&1; then
  # Vercel's image already ships Rust with rustup (in /rust/bin): just make
  # sure the stable toolchain and the WebAssembly target are there.
  echo "Using the existing rustup at $(command -v rustup)"
  rustup toolchain install stable --profile minimal --target wasm32-unknown-unknown --no-self-update
  rustup default stable
else
  echo "Installing Rust…"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | RUSTUP_INIT_SKIP_PATH_CHECK=yes sh -s -- -y --no-modify-path \
        --profile minimal --target wasm32-unknown-unknown
  echo "export PATH=\"\$HOME/.cargo/bin:\$PATH\"" >> "$TOOLS/env"
fi
. "$TOOLS/env"

if [ ! -x "$TOOLS/bin/trunk" ]; then
  echo "Installing Trunk ${TRUNK_VERSION}…"
  # The musl build is statically linked, so it runs on Vercel's older glibc.
  curl -sSfL "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-x86_64-unknown-linux-musl.tar.gz" \
    | tar -xz -C "$TOOLS/bin"
fi

rustc --version
cargo --version
trunk --version
