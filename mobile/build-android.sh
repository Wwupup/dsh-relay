#!/usr/bin/env bash
# Reproducible Linux / WSL launcher for the personal ARM64 preview. No adb install.
set -euo pipefail
cd "$(dirname "$0")"
python3 prepare.py
if [[ -f "$HOME/.cargo/env" ]]; then source "$HOME/.cargo/env"; fi
export JAVA_HOME="${JAVA_HOME:-$(dirname "$(dirname "$(readlink -f "$(command -v javac)")")")}"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/android-sdk}"
export NDK_HOME="${NDK_HOME:-$ANDROID_HOME/ndk/27.0.12077973}"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/cmdline-tools/latest/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/dsh-mobile-target}"
tools="$ANDROID_HOME/build-tools/${BUILD_TOOLS_VERSION:-37.0.0}"
[[ -x $tools/apksigner && -d $NDK_HOME ]] || { echo "请检查 Android SDK、NDK_HOME 和 build-tools" >&2; exit 1; }
[[ -x node_modules/.bin/tauri ]] || npm ci
chmod +x src-tauri/gen/android/gradlew
npm run tauri -- android build --ci --target aarch64 --apk
input=src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk
"$tools/zipalign" -c -P 16 4 "$input"
if [[ ${1:-} == --unsigned ]]; then
  mkdir -p ../dist
  cp "$input" ../dist/DSH-Relay-android-arm64-unsigned.apk
  exit 0
fi
# Store a dedicated personal preview key outside the project, never in the APK.
# A production release should instead use a separately managed signing service.
keys="${XDG_DATA_HOME:-$HOME/.local/share}/dsh-relay/preview"
(
  umask 077
  mkdir -p "$keys"
  if [[ ! -e $keys/signing.p12 && ! -e $keys/pass ]]; then
    head -c 32 /dev/urandom | base64 > "$keys/pass"
    keytool -genkeypair -alias preview -keyalg RSA -keysize 3072 -validity 3650 \
      -storetype PKCS12 -keystore "$keys/signing.p12" -storepass:file "$keys/pass" \
      -dname 'CN=DSH Relay Personal Preview'
  fi
)
mkdir -p ../dist
output=../dist/DSH-Relay-android-arm64.apk
"$tools/apksigner" sign --ks "$keys/signing.p12" --ks-pass "file:$keys/pass" \
  --v4-signing-enabled false --out "$output" "$input"
"$tools/apksigner" verify --verbose --print-certs "$output"
"$tools/zipalign" -c -P 16 4 "$output"
(cd ../dist && sha256sum DSH-Relay-android-arm64.apk | tee DSH-Relay-android-arm64.apk.sha256)
