#!/bin/bash
# Build the iOS app. Usage: [RAPP_SPEECH=apple|wx] build-ios.sh [sim|device|ipa] [--install <udid>]
#   RAPP_SPEECH picks the speech engines built in (official design 2026-12-01): wx (default: WeChat IME's offline
#   model, downloaded by the app at the first voice press, with the system's recognisers until then and on
#   iPhones without dotprod) or apple (the system's only). The model files are never bundled.
#   sim     arm64 simulator app            -> gui/build/ios/iphonesimulator/Runner.app
#   device  development-signed ipa         -> gui/build/ios/ipa/ (with --install: installed and launched on <udid>)
#   ipa     app-store ipa for TestFlight   -> gui/build/ios/ipa/
# RAPP_STORE=1 makes the App Store variant of any mode: system speech only, no 雾凇 data (GPL-3.0) and none of the
#   built-in input method's settings, no theme pictures (films' logos). The built app is checked for leftovers. A TestFlight or App Store upload uses
#   RAPP_STORE=1 build-ios.sh ipa.
# Needs no key and passes none as a --dart-define: the key and relay address are typed into the app at run time.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
mode=${1:-sim}
shift || true
udid=
if [ "${1:-}" = "--install" ]; then
  udid=${2:?usage: build-ios.sh [sim|device|ipa] [--install <udid>]}
fi
flutter=${FLUTTER:-$HOME/development/flutter/bin/flutter}
bundle=com.rapphub.rapp
export PATH=$HOME/.cargo/bin:$PATH
store=${RAPP_STORE:-}
defines=()
if [ -n "$store" ]; then
  if [ "${RAPP_SPEECH:-apple}" != apple ]; then
    echo "RAPP_STORE=1 ships the system's speech only, not RAPP_SPEECH=$RAPP_SPEECH" >&2
    exit 2
  fi
  RAPP_SPEECH=apple
  defines=(--dart-define=RAPP_STORE=true)
fi
speech=${RAPP_SPEECH:-wx}
case $speech in
apple | wx) ;;
*)
  echo "RAPP_SPEECH is apple or wx, not '$speech'" >&2
  exit 2
  ;;
esac
# Flutter hands FLUTTER_XCODE_<name> to xcodebuild as the build setting <name> (gui/Speech.xcconfig).
export FLUTTER_XCODE_RAPP_SPEECH=$speech

# wx (the default): WeChat's offline speech engine rides inside the hub's library (its speech-wx feature; iOS
# links one Rust static library). No +dotprod for the crate: only the model's `sdot` kernel is compiled with it
# and it runs only where the CPU has it, so A12 and older iPhones keep the system's recogniser (official design
# 2026-12-01 §3). The model itself is downloaded by the app, never bundled.
hub_args=()
if [ "$speech" = wx ]; then
  hub_args=(--features speech-wx)
fi
hub() { (cd "$repo/rust" && cargo build --release -p rapp-hub-ffi --target "$1" ${hub_args[@]+"${hub_args[@]}"}); }

# The input method's data. The store variant builds with an empty folder in its place and puts the real one back
# at the end; after a kill in between, fetch.sh sees its version file missing and unpacks the data again.
rime=$repo/gui/packages/rapp_rime
data=$rime/ios/rapp_rime/Sources/rapp_rime/RimeData
kept=$rime/vendor/RimeData.kept
# The themes' pictures show films' logos: the store variant goes without them too. They are in git, so a kill in
# between is mended by the next run of any mode (or git checkout).
art=$repo/gui/assets/themes
art_kept=$repo/gui/build/themes.kept
art_back() {
  if [ -d "$art_kept" ]; then
    rm -rf "$art"
    mv "$art_kept" "$art"
  fi
}
rime_back() {
  if [ -d "$kept" ]; then
    rm -rf "$data"
    mv "$kept" "$data"
  fi
}
rime_data() {
  art_back
  "$rime/scripts/fetch.sh"
  [ -n "$store" ] || return 0
  rm -rf "$kept"
  trap 'rime_back; art_back' EXIT
  mkdir -p "$repo/gui/build"
  mv "$art" "$art_kept"
  mkdir -p "$art"
  echo "App Store build: no theme pictures" >"$art/README"
  mv "$data" "$kept"
  mkdir -p "$data"
  echo "App Store build: no input method data" >"$data/README"
}

# The store variant must hold neither 雾凇's data, nor the themes' pictures, nor the WeChat engine.
store_check() { # app
  [ -n "$store" ] || return 0
  local bad
  bad=$(find "$1" \( -name '*.dict.yaml' -o -name '*.schema.yaml' -o -name '*.lua' -o -name 'rapp_rime_data_version' \
    -o -name '*.xnet' -o -name 'dict.decoder.utf8.txt' -o -name 'overview_*.png' \) -print)
  if [ -n "$bad" ]; then
    echo "not fit for the App Store, the app holds:" >&2
    echo "$bad" >&2
    exit 1
  fi
  # Counted, not `grep -q`: under pipefail an early exit would fail `strings`.
  if [ "$(strings -a "$1/Runner" | grep -cE 'wx_unpack|dict\.decoder\.utf8|\.xnet' || true)" != 0 ]; then
    echo "not fit for the App Store: the WeChat speech engine is linked in" >&2
    exit 1
  fi
  if [ ! -f "$1/PrivacyInfo.xcprivacy" ]; then
    echo "not fit for the App Store: PrivacyInfo.xcprivacy is missing" >&2
    exit 1
  fi
  echo "store check passed: $1"
}

case $mode in
sim)
  hub aarch64-apple-ios-sim
  rime_data
  (cd "$repo/gui" && "$flutter" build ios --simulator ${defines[@]+"${defines[@]}"})
  store_check "$repo/gui/build/ios/iphonesimulator/Runner.app"
  if [ -n "$udid" ]; then
    xcrun simctl install "$udid" "$repo/gui/build/ios/iphonesimulator/Runner.app"
    xcrun simctl launch "$udid" $bundle
  fi
  ;;
device|ipa)
  hub aarch64-apple-ios
  rime_data
  method=development
  [ "$mode" = ipa ] && method=app-store
  (cd "$repo/gui" && "$flutter" build ipa --export-method $method ${defines[@]+"${defines[@]}"})
  store_check "$repo/gui/build/ios/archive/Runner.xcarchive/Products/Applications/Runner.app"
  if [ "$mode" = device ] && [ -n "$udid" ]; then
    ipa=$(ls "$repo"/gui/build/ios/ipa/*.ipa | head -1)
    xcrun devicectl device install app --device "$udid" "$ipa"
    xcrun devicectl device process launch --device "$udid" --terminate-existing $bundle
  fi
  ;;
*)
  echo "usage: build-ios.sh [sim|device|ipa] [--install <udid>]" >&2
  exit 2
  ;;
esac
