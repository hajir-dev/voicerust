#!/bin/sh
# Tests and builds VoiceRust on macOS.
set -eu
cd "$(dirname "$0")"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
export MACOSX_DEPLOYMENT_TARGET=12.0
cargo test --release --locked
cargo build --release --locked
