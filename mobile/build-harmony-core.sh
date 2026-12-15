#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/src-tauri"
if ! command -v cargo >/dev/null; then source "$HOME/.cargo/env"; fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/dsh-mobile-target}"
triple=aarch64-unknown-linux-ohos
cargo rustc --locked --release --no-default-features -p relay-mobile-core --target "$triple" --crate-type staticlib
install -Dm644 "$CARGO_TARGET_DIR/$triple/release/librelay_mobile_core.a" ../../target/harmony/librelay_mobile_core.a
