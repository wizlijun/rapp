#!/usr/bin/env bash
# Android build. Usage: build-android.sh [debug|release] [--install <serial>] [--build-name <x.y.z> --build-number <N>]
#   debug    debug-signed  -> gui/build/app/outputs/flutter-apk/app-debug.apk (last line: its path)
#   release  release-signed -> dist/rapp-<version>-android-arm64.apk (last lines: sha256, size, path); key from scripts/android-keygen.sh
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
usage() {
  echo "usage: build-android.sh [debug|release] [--install <serial>] [--build-name <x.y.z> --build-number <N>]" >&2
  exit 2
}
mode="${1:-debug}"
case "$mode" in debug | release) ;; *) usage ;; esac
shift || true
serial="" name="" number=""
while [ $# -gt 0 ]; do
  [ $# -ge 2 ] && [ -n "$2" ] && [ "${2#-}" = "$2" ] || usage
  case "$1" in
  --install) serial="$2" ;;
  --build-name) name="$2" ;;
  --build-number) number="$2" ;;
  *) usage ;;
  esac
  shift 2
done
override=()
if [ -n "$name$number" ]; then
  [ -n "$name" ] && [ -n "$number" ] || usage
  override=(--build-name "$name" --build-number "$number")
  echo "测试构建：版本号被覆盖，这个包不能发" >&2
fi

sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export ANDROID_HOME="$sdk"
bt="$sdk/build-tools/36.0.0"
adb="$sdk/platform-tools/adb"

# release: find the key (and the checking tools) before anything is built
if [ "$mode" = release ]; then
  props="${RAPP_ANDROID_KEY_PROPS:-$HOME/.rapp/android-release.properties}"
  store=""
  [ -f "$props" ] && store="$(sed -n 's/^storeFile=//p' "$props" | head -1)"
  if [ -z "$store" ] || [ ! -f "$store" ]; then
    echo "没有发版密钥：${props}（生成见 scripts/android-keygen.sh）" >&2
    exit 1
  fi
  export RAPP_ANDROID_KEY_PROPS="$props"
  for t in apksigner zipalign; do
    [ -x "$bt/$t" ] || { echo "找不到 ${t}：${bt}/${t}（装 build-tools;36.0.0）" >&2; exit 1; }
  done
fi
if [ -n "$serial" ] && [ ! -x "$adb" ]; then
  echo "找不到 adb：${adb}（装 platform-tools）" >&2
  exit 1
fi

export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$sdk/ndk/28.2.13676358}"
# AGP needs JDK 17–21; a newer JAVA_HOME (Homebrew's openjdk is 27 here) fails deep in Gradle.
jdk21="${RAPP_JDK21:-/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home}"
java_major() { "$1/bin/java" -version 2>&1 | sed -n 's/.*version "\([0-9]*\).*/\1/p' | head -1; }
export JAVA_HOME="${JAVA_HOME:-$jdk21}"
jv="$( [ -x "$JAVA_HOME/bin/java" ] && java_major "$JAVA_HOME" || true)"
if [ -n "$jv" ] && [ "$jv" -gt 21 ] && [ -x "$jdk21/bin/java" ]; then
  echo "JAVA_HOME 是 JDK ${jv}，AGP 要 17–21，这次改用 ${jdk21}" >&2
  export JAVA_HOME="$jdk21"
  jv="$(java_major "$JAVA_HOME" || true)"
fi
if [ -z "$jv" ]; then
  echo "找不到 JDK：${JAVA_HOME}/bin/java（装 openjdk@21，或设 JAVA_HOME）" >&2
  exit 1
fi
if [ "$jv" -gt 21 ]; then
  echo "JDK ${jv} 太新，AGP 要 17–21（设 JAVA_HOME 为 openjdk@21）" >&2
  exit 1
fi
if [ "$jv" -lt 17 ]; then
  echo "JDK ${jv} 太旧，AGP 要 17–21（设 JAVA_HOME 为 openjdk@21）" >&2
  exit 1
fi
export PATH="$JAVA_HOME/bin:$PATH"
cargo="${CARGO:-$HOME/.cargo/bin/cargo}"
flutter="${FLUTTER:-$HOME/development/flutter/bin/flutter}"
[ -d "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt" ] || {
  echo "找不到 NDK：${ANDROID_NDK_HOME}（装 ndk;28.2.13676358，或设 ANDROID_NDK_HOME）" >&2
  exit 1
}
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
(cd "$repo/gui" && "$flutter" build apk "--$mode" --target-platform android-arm64 ${override[@]+"${override[@]}"}) || status=$?
(cd "$repo" && git checkout -- gui/pubspec.lock)
[ "$status" = 0 ] || exit "$status"
apk="$repo/gui/build/app/outputs/flutter-apk/app-$mode.apk"

if [ "$mode" = release ]; then
  # signed with the release key, never the debug certificate
  certs="$("$bt/apksigner" verify --print-certs "$apk" 2>&1)" || {
    echo "FAIL: apksigner verify failed" >&2
    printf '%s\n' "$certs" >&2
    exit 1
  }
  if [[ $certs == *"CN=Android Debug"* ]]; then
    echo "FAIL: signed with the debug certificate" >&2
    exit 1
  fi
  echo "signer: $(printf '%s\n' "$certs" | sed -n 's/^Signer #1 certificate DN: //p' | head -1)"
  # 16 KB page alignment of the uncompressed .so entries
  aligned="$("$bt/zipalign" -c -P 16 4 "$apk" 2>&1)" || {
    echo "FAIL: zipalign -c -P 16 4" >&2
    printf '%s\n' "$aligned" >&2
    exit 1
  }
  ver="${name:-$(sed -n 's/^version: \([0-9.]*\).*/\1/p' "$repo/gui/pubspec.yaml")}"
  mkdir -p "$repo/dist"
  out="$repo/dist/rapp-$ver-android-arm64.apk"
  cp "$apk" "$out"
  apk="$out"
  echo "sha256 $(shasum -a 256 "$apk" | cut -d' ' -f1)"
  echo "size $(stat -f %z "$apk")"
fi
echo "$apk"

if [ -n "$serial" ]; then
  "$adb" -s "$serial" install -r "$apk"
fi
