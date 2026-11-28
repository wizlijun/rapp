#!/usr/bin/env bash
# Android build: `build-android.sh debug` builds librapp_android.so (arm64-v8a), checks it,
# packs it into the debug APK. `release` is P3.
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
mode="${1:-debug}"
if [ "$mode" = release ]; then
  echo "release 包在 P3" >&2
  exit 1
fi
[ "$mode" = debug ] || { echo "usage: $0 debug" >&2; exit 2; }

sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export ANDROID_HOME="$sdk"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$sdk/ndk/28.2.13676358}"
if [ -z "${JAVA_HOME:-}" ]; then
  export JAVA_HOME=/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home
fi
cargo="${CARGO:-$HOME/.cargo/bin/cargo}"
flutter="${FLUTTER:-$HOME/development/flutter/bin/flutter}"
llvm="$(echo "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin)"

(cd "$repo/rust" && "$cargo" ndk -t arm64-v8a -P 34 build --release -p rapp-android-ffi)
dst="$repo/gui/android/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$dst"
cp "$repo/rust/target/aarch64-linux-android/release/librapp_android.so" "$dst/"
so="$dst/librapp_android.so"
ls -l "$so"

# exports: exactly 10 rapp_* symbols (5 hub, 5 session)
syms="$("$llvm/llvm-nm" -D --defined-only "$so" | awk '{print $3}' | /usr/bin/grep '^rapp_' | sort)"
total="$(printf '%s\n' "$syms" | /usr/bin/grep -c . || true)"
hub="$(printf '%s\n' "$syms" | /usr/bin/grep -c '^rapp_hub_' || true)"
sess="$(printf '%s\n' "$syms" | /usr/bin/grep -c '^rapp_session_' || true)"
echo "exports: $total rapp_* ($hub hub, $sess session)"
if [ "$total" != 10 ] || [ "$hub" != 5 ] || [ "$sess" != 5 ]; then
  echo "FAIL: expected 10 rapp_* exports (5 hub + 5 session)" >&2
  printf '%s\n' "$syms" >&2
  exit 1
fi

# every LOAD segment aligned to 16 KB (0x4000)
loads="$("$llvm/llvm-readelf" -lW "$so" | /usr/bin/grep -E '^ +LOAD')"
bad="$(printf '%s\n' "$loads" | awk '$NF != "0x4000"' | /usr/bin/grep -c . || true)"
echo "LOAD alignment: $(printf '%s\n' "$loads" | /usr/bin/grep -c .) segments, $bad not 0x4000"
if [ "$bad" != 0 ]; then
  echo "FAIL: LOAD segment alignment is not 0x4000" >&2
  exit 1
fi

status=0
(cd "$repo/gui" && "$flutter" build apk --debug --target-platform android-arm64) || status=$?
(cd "$repo" && git checkout -- gui/pubspec.lock)
[ "$status" = 0 ] || exit "$status"
echo "$repo/gui/build/app/outputs/flutter-apk/app-debug.apk"
