#!/bin/bash
# Build dist/rapp-<version>-macos-<arch>.pkg and its auto-update zip (GUI + service + hub + Swift
# host/client in one app).
# Needs: Xcode, cargo ($HOME/.cargo/bin), flutter ($HOME/development/flutter/bin).
#
# Signing identity order (scripts/lib/sign-check.sh): RAPP_SIGN_APP (a SHA-1;
# set but empty = force ad-hoc) > "Developer ID Application" (hardened runtime,
# timestamp) > "Apple Development" > ad-hoc. "Apple Distribution" is never used.
# With a "Developer ID Installer" identity the pkg is signed too, and if the
# notarytool profile exists (xcrun notarytool store-credentials rapp-notary ...)
# the pkg is notarized and stapled, and so is the app the zip carries. Override with RAPP_SIGN_PKG / RAPP_NOTARY_PROFILE.
# RAPP_NOTARIZE=<program>: notarize with "<program> <file>" (exit 0 = accepted) instead of notarytool, e.g. one that
# uploads around a proxy. The app is signed with Release.entitlements: what Xcode signed it with may carry
# get-task-allow, which notarization refuses.
# Sub-programs get fixed identifiers (com.rapp.service/hub/term/cli/host/client) so the
# designated requirement stays stable. An ad-hoc result (cdhash requirement)
# fails the build unless RAPP_ALLOW_ADHOC=1 (local builds only).
# RAPP_LINUX_HEADLESS=<dist/rapp-<version>-linux-arm64-headless.tar.gz> (from package-linux-headless.sh, built
# before this script because dist/ is wiped): checked (name, version, SHA256SUMS, contents), kept aside like the APK,
# put back into dist/ with its SHA256SUMS and written into latest.json as linux-arm64-headless.
# Optional argument: the APK from `build-android.sh release`. It is checked first
# (name, versionName, versionCode against pubspec, no bundled speech model files), then shipped in dist/ and latest.json.
# RAPP_SPEECH=xasr (default on arm64: the X-ASR offline speech engine, its model downloaded by the user in 全局设置,
# with the system's recognisers until then) or apple (system recognisers only; the only one on x86_64, which ONNX
# Runtime no longer supports) picks what is built in (X-ASR design 2026-12-08). The model files are never packaged.
# RAPP_PKG_SYSTEM=1 builds only a test pkg, dist/rapp-<version>-macos-<arch>-system-test.pkg, whose postinstall has SYSTEM_MODE=1
# (macOS system service design §9): no zip or latest.json, so nothing advertises it to auto-update. No APK then.
# RAPP_ARCH=arm64 (default) or x86_64 selects the macOS CPU architecture.
# RAPP_ROUNDTABLE_APP=<rapp-roundtable.app> (the round table's public build, rt-mac-pack spec §3): checked first
# (roundtable_app_check: bundle id, rapp-public.json, no picture but the default theme's and the Recruit's), kept aside like the APK, put in
# rapp.app/Contents/Helpers/ and signed inside out with the rest. Unset: rapp.app carries no round table window, and
# 「圆桌骑士」 on such a Mac says so (unless the person has a copy of their own).
# RAPP_RELEASE_NOTES goes into latest.json as "notes". RAPP_HOST_NOTE (optional, one line): what a Host does once its
# device is on this version, written as "host"; the device wakes its Host with it once (reliability step 1 §5.2).
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
export PATH="$HOME/.cargo/bin:$HOME/development/flutter/bin:$PATH"
# Pin deployment target so Rust / cc / Swift / Xcode all emit minos 14.0 even on newer macOS hosts.
export MACOSX_DEPLOYMENT_TARGET=14.0
ARCH=${RAPP_ARCH:-arm64}
case $ARCH in
arm64)
    RUST_TARGET=aarch64-apple-darwin
    PLATFORM=macos-arm64
    SPEECH=${RAPP_SPEECH:-xasr}
    ;;
x86_64)
    RUST_TARGET=x86_64-apple-darwin
    PLATFORM=macos-x86_64
    SPEECH=${RAPP_SPEECH:-apple}
    ;;
*)
    echo "RAPP_ARCH is arm64 or x86_64, not '$ARCH'" >&2
    exit 2
    ;;
esac
case $ARCH/$SPEECH in
*/apple | arm64/xasr) ;;
*)
    echo "RAPP_SPEECH is apple or (arm64 only) xasr, not '$SPEECH'" >&2
    exit 2
    ;;
esac
# Flutter hands FLUTTER_XCODE_<name> to xcodebuild as the build setting <name> (gui/Speech.xcconfig).
export FLUTTER_XCODE_RAPP_SPEECH=$SPEECH
export FLUTTER_XCODE_RAPP_RUST_RELEASE_DIR="$ROOT/rust/target/$RUST_TARGET/release"
DIST=$ROOT/dist
source "$ROOT/scripts/lib/sign-check.sh"
source "$ROOT/scripts/lib/release.sh"
# By SHA-1: names can repeat (an expired and a renewed cert), hashes cannot.
identity() { security find-identity -v -p basic | sed -n "s/^ *[0-9]*) \([0-9A-F]\{40\}\) \"$1:.*/\1/p" | head -1; }
read -r KIND SIGN_ID < <(pick_identity "$(security find-identity -v -p basic)" "${RAPP_SIGN_APP+set}" "${RAPP_SIGN_APP-}")
SIGN_PKG=${RAPP_SIGN_PKG-$(identity "Developer ID Installer")}
NOTARY=${RAPP_NOTARY_PROFILE:-rapp-notary}
echo "== signing: app $KIND; pkg ${SIGN_PKG:-unsigned}"
VERSION=$(sed -n 's/^version: \([0-9.]*\).*/\1/p' gui/pubspec.yaml)
APK_ARG=${1:-}
SYSTEM_PKG=${RAPP_PKG_SYSTEM:-0}
case $SYSTEM_PKG in
0) ;;
1) [ -z "$APK_ARG" ] || { echo "RAPP_PKG_SYSTEM=1 只打测试 pkg，不带 APK" >&2; exit 2; } ;;
*) echo "RAPP_PKG_SYSTEM is 0 or 1, not '$SYSTEM_PKG'" >&2; exit 2 ;;
esac
if [ -n "$APK_ARG" ]; then
    [ -f "$APK_ARG" ] || { echo "没有这个 APK：$APK_ARG" >&2; exit 1; }
    APK_STASH=$(mktemp -d)/$(basename "$APK_ARG")
    cp "$APK_ARG" "$APK_STASH"
    # dist/ is wiped below, which takes the original APK with it. If the script fails after that, put the
    # stashed copy back (it is moved into place on success, so a good run leaves nothing to restore).
    apk_restore() {
        local rc=$?
        if [ "$rc" -ne 0 ] && [ -n "${APK_WIPED-}" ] && [ -f "$APK_STASH" ]; then
            mkdir -p "$DIST" && cp "$APK_STASH" "$DIST/$(basename "$APK_STASH")" &&
                echo "打包失败，APK 已放回 $DIST/$(basename "$APK_STASH")" >&2
        fi
    }
    trap apk_restore EXIT
    CODE=$(sed -n 's/^version: [0-9.]*+\([0-9]*\).*/\1/p' gui/pubspec.yaml)
    AAPT2=${AAPT2:-$HOME/Library/Android/sdk/build-tools/36.0.0/aapt2}
    [ -x "$AAPT2" ] || { echo "找不到 aapt2：$AAPT2" >&2; exit 1; }
    apk_asset_check "$APK_STASH" "$VERSION" || exit 1
    apk_no_model_check "$APK_STASH" || exit 1
    apk_badging_check "$("$AAPT2" dump badging "$APK_STASH" | head -1)" "$VERSION" "$CODE" || exit 1
fi
HEADLESS_ARG=${RAPP_LINUX_HEADLESS:-}
if [ -n "$HEADLESS_ARG" ]; then
    [ "$SYSTEM_PKG" = 0 ] || { echo "RAPP_PKG_SYSTEM=1 只打测试 pkg，不带无界面 Linux 包" >&2; exit 2; }
    headless_asset_check "$HEADLESS_ARG" "$VERSION" || exit 1
    HEADLESS_STASH=$(mktemp -d)
    cp "$HEADLESS_ARG" "${HEADLESS_ARG%.tar.gz}-SHA256SUMS" "$HEADLESS_STASH/"
    # As with the APK: put it back when the script fails after dist/ was wiped.
    stash_restore() {
        local rc=$?
        if declare -F apk_restore >/dev/null; then
            (exit "$rc")
            apk_restore
        fi
        if [ "$rc" -ne 0 ] && [ -n "${APK_WIPED-}" ] && [ -n "$(ls -A "$HEADLESS_STASH" 2>/dev/null)" ]; then
            mkdir -p "$DIST" && cp "$HEADLESS_STASH"/* "$DIST/" &&
                echo "打包失败，无界面 Linux 包已放回 $DIST" >&2
        fi
    }
    trap stash_restore EXIT
fi
RT_ARG=${RAPP_ROUNDTABLE_APP:-}
if [ -n "$RT_ARG" ]; then
    RT_VERSION=$(roundtable_app_check "$RT_ARG") || exit 1
    RT_STASH=$(mktemp -d)/rapp-roundtable.app
    ditto "$RT_ARG" "$RT_STASH"
    echo "== round table window: $RT_VERSION ($RT_ARG)"
else
    echo "!! no round table window (RAPP_ROUNDTABLE_APP unset): rapp.app carries none"
fi
rm -rf "$DIST" && mkdir -p "$DIST"
APK_WIPED=1

echo "== swift (rapp-host, rapp-client; $ARCH)"
swift build -c release --arch "$ARCH"
SWIFT_BIN=$(swift build -c release --arch "$ARCH" --show-bin-path)

echo "== rust (rapp-service, rapp-hub, rapp-term, rapp-center, rapp-cli, rapp-daemon; $RUST_TARGET)"
(cd rust && cargo build --release --target "$RUST_TARGET" -p rapp-service -p rapp-hub -p rapp-term -p rapp-center -p rapp-cli -p rapp-svc-macos)
# The speech engine's static library, which the Runner links (gui/Speech.xcconfig).
if [ "$SPEECH" = xasr ]; then (cd rust && cargo build --release --target "$RUST_TARGET" -p rapp-speech-xasr); fi

echo "== flutter (rapp.app; $ARCH)"
# Universal builds fail in lipo with this Xcode; ship one architecture per bundle.
# Drop stale Flutter Assemble outputs so switching ARCHS always rebuilds App.framework for $ARCH.
rm -rf gui/macos/Flutter/ephemeral/tripwire gui/build/macos/Build/Products/Release/App.framework
(cd gui && FLUTTER_XCODE_ARCHS="$ARCH" flutter build macos --release)

echo "== bundle ($ARCH)"
APP=$DIST/stage/rapp.app
mkdir -p "$DIST/stage"
cp -R gui/build/macos/Build/Products/Release/rapp.app "$APP"
cp rust/target/$RUST_TARGET/release/rapp-service rust/target/$RUST_TARGET/release/rapp-hub rust/target/$RUST_TARGET/release/rapp-term rust/target/$RUST_TARGET/release/rapp-center rust/target/$RUST_TARGET/release/rapp-daemon rust/target/$RUST_TARGET/release/rapp-cli "$APP/Contents/MacOS/"
# The system-mode launchd jobs; system-install.sh copies them to /Library (design §4). Sealed with the app.
mkdir -p "$APP/Contents/Resources/launchd"
cp scripts/pkg/system/*.plist "$APP/Contents/Resources/launchd/"
# `sudo rapp screen install` runs this (follow-the-screen spec); sealed with the app like the plists.
cp scripts/pkg/screen-install.sh "$APP/Contents/Resources/screen-install.sh"
chmod 0755 "$APP/Contents/Resources/screen-install.sh"
# `rapp-host app` reads each app's parameters from here (../Resources next to it); sealed with the app.
cp gui/assets/app_actions.json "$APP/Contents/Resources/app_actions.json"
cp "$SWIFT_BIN/rapp-host" "$SWIFT_BIN/rapp-client" "$APP/Contents/MacOS/"
# The round table's window (rt-mac-pack spec §3): a whole app in Helpers, sealed with rapp.app and updated with it.
RT_BIN=
if [ -n "${RT_STASH-}" ]; then
    mkdir -p "$APP/Contents/Helpers"
    ditto "$RT_STASH" "$APP/Contents/Helpers/rapp-roundtable.app"
    RT_BIN="$APP/Contents/Helpers/rapp-roundtable.app/Contents/MacOS/rapp-roundtable"
fi
# Verify every bundled Mach-O binary carries $ARCH before signing.
for bin in "$APP/Contents/MacOS/rapp" \
    "$APP/Contents/MacOS/rapp-service" "$APP/Contents/MacOS/rapp-hub" \
    "$APP/Contents/MacOS/rapp-term" "$APP/Contents/MacOS/rapp-center" \
    "$APP/Contents/MacOS/rapp-daemon" "$APP/Contents/MacOS/rapp-cli" \
    "$APP/Contents/MacOS/rapp-host" "$APP/Contents/MacOS/rapp-client" \
    "$APP/Contents/Frameworks/App.framework/Versions/A/App" \
    "$APP/Contents/Frameworks/FlutterMacOS.framework/Versions/A/FlutterMacOS" ${RT_BIN:+"$RT_BIN"}; do
    archs=$(lipo -archs "$bin" 2>/dev/null || true)
    if ! printf '%s\n' "$archs" | tr ' ' '\n' | grep -qx "$ARCH"; then
        echo "binary $bin has archs '$archs', expected $ARCH" >&2
        exit 1
    fi
done
# Inside out: frameworks, helpers (with fixed identifiers), then the app (with Release.entitlements).
SIGN=(codesign --force $(runtime_flags "$KIND") --sign "$SIGN_ID")
if [ "$KIND" != adhoc ]; then
    "${SIGN[@]}" "$APP"/Contents/Frameworks/*.framework
fi
# Identifiers: -i com.rapp.service / com.rapp.hub / com.rapp.term / com.rapp.center / com.rapp.cli / com.rapp.host / com.rapp.client /
# com.rapp.daemon (EXPECTED_IDS).
# rapp-service and rapp-term also get the Apple Events entitlement (sign-check.sh).
for pair in $EXPECTED_IDS; do
    ent=$(apple_events_entitlements "${pair%%:*}" "$ROOT")
    "${SIGN[@]}" ${ent:+--entitlements "$ent"} -i "${pair#*:}" "$APP/Contents/MacOS/${pair%%:*}"
done
# The round table's window before the app that holds it; its own identifier, no entitlements (a WebKit window).
if [ -n "$RT_BIN" ]; then
    "${SIGN[@]}" -i app.rapp.roundtable "$APP/Contents/Helpers/rapp-roundtable.app"
fi
"${SIGN[@]}" --entitlements gui/macos/Runner/Release.entitlements "$APP"
if codesign -d --entitlements - --xml "$APP" 2>/dev/null | grep -q get-task-allow; then
    echo "rapp.app is signed with get-task-allow; notarization refuses it" >&2
    exit 1
fi
codesign --verify --deep --strict "$APP"
# Read back from the signed app: missing on any of these, macOS refuses new terminals without ever asking.
for bin in rapp rapp-service rapp-term; do
    if ! grants_apple_events "$(codesign -d --entitlements - --xml "$APP/Contents/MacOS/$bin" 2>/dev/null)"; then
        echo "$bin is signed without com.apple.security.automation.apple-events" >&2
        exit 1
    fi
done
for pair in $EXPECTED_IDS; do
    got=$(identifier_of "$(codesign -d -v "$APP/Contents/MacOS/${pair%%:*}" 2>&1)")
    if [ "$got" != "${pair#*:}" ]; then
        echo "identifier of ${pair%%:*} is '$got', expected ${pair#*:}" >&2
        exit 1
    fi
done
DR=$(codesign -d -r- "$APP" 2>&1)
echo "$DR"
if is_cdhash_dr "$DR" && [ "${RAPP_ALLOW_ADHOC-}" != 1 ]; then
    echo "release build is ad-hoc (cdhash DR); set RAPP_ALLOW_ADHOC=1 for local builds" >&2
    exit 1
fi

echo "== pkg (installs to /Applications, starts the LaunchAgent, opens the GUI)"
# Not relocatable: otherwise Installer "upgrades" any other rapp.app it finds
# (e.g. gui/build/...) instead of writing /Applications/rapp.app.
# pkgbuild on macOS 27 prints "write: Permission denied" x4 on stderr; harmless.
pkgbuild --analyze --root "$DIST/stage" "$DIST/component.plist" >/dev/null
plutil -replace 0.BundleIsRelocatable -bool NO "$DIST/component.plist"
# The pkg's scripts: postinstall and the system-install.sh it calls. The committed postinstall keeps SYSTEM_MODE=0;
# the system-mode test pkg gets a copy with the switch flipped (system_mode_on fails if there is nothing to flip).
PKG_SCRIPTS=$DIST/pkg-scripts
mkdir -p "$PKG_SCRIPTS"
cp scripts/pkg/system-install.sh "$PKG_SCRIPTS/"
if [ "$SYSTEM_PKG" = 1 ]; then
    system_mode_on scripts/pkg/postinstall "$PKG_SCRIPTS/postinstall"
    PKG=$DIST/rapp-$VERSION-$PLATFORM-system-test.pkg
else
    cp scripts/pkg/postinstall "$PKG_SCRIPTS/"
    PKG=$DIST/rapp-$VERSION-$PLATFORM.pkg
fi
pkgbuild --root "$DIST/stage" --component-plist "$DIST/component.plist" \
    --install-location /Applications --scripts "$PKG_SCRIPTS" \
    --identifier com.rapp.pkg --version "$VERSION" "$DIST/component.pkg" >/dev/null
productbuild --quiet ${SIGN_PKG:+--sign "$SIGN_PKG" --timestamp} --package "$DIST/component.pkg" "$PKG"
rm -r "$DIST/component.plist" "$DIST/component.pkg" "$PKG_SCRIPTS"
if [ -n "$SIGN_PKG" ] && [ "$KIND" = devid ] && [ -n "${RAPP_NOTARIZE-}" ]; then
    echo "== notarize ($RAPP_NOTARIZE)"
    "$RAPP_NOTARIZE" "$PKG"
    xcrun stapler staple "$PKG"
    xcrun stapler staple "$APP"
elif [ -n "$SIGN_PKG" ] && [ "$KIND" = devid ] && xcrun notarytool history --keychain-profile "$NOTARY" >/dev/null 2>&1; then
    echo "== notarize (profile $NOTARY)"
    xcrun notarytool submit "$PKG" --keychain-profile "$NOTARY" --wait
    xcrun stapler staple "$PKG"
    xcrun stapler staple "$APP"
elif [ -n "$SIGN_PKG" ]; then
    echo "!! pkg signed but not notarized (no Developer ID app signature or no notarytool profile \"$NOTARY\")"
fi

if [ "$SYSTEM_PKG" != 1 ]; then
    echo "== release outputs (zip, latest.json)"
    ZIP=$DIST/rapp-$VERSION-$PLATFORM.zip
    ditto -c -k --keepParent "$APP" "$ZIP"
    RELEASE_BASE=${RAPP_RELEASE_BASE:-https://github.com/wizlijun/rapp/releases/download/v$VERSION}
    APK_OUT='(no android apk)'
    if [ -n "${APK_STASH-}" ]; then
        APK=$DIST/rapp-$VERSION-android-arm64.apk
        mv "$APK_STASH" "$APK"
        write_manifest "$DIST/latest.json" "$VERSION" "$RELEASE_BASE/rapp-$VERSION-$PLATFORM.zip" \
            "$(shasum -a 256 "$ZIP" | cut -d' ' -f1)" "$(stat -f %z "$ZIP")" "${RAPP_RELEASE_NOTES-}" \
            "$PLATFORM" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$RELEASE_BASE/rapp-$VERSION-android-arm64.apk" \
            "$(shasum -a 256 "$APK" | cut -d' ' -f1)" "$(stat -f %z "$APK")"
        APK_OUT="\"$DIST/rapp-$VERSION-android-arm64.apk\""
    else
        write_manifest "$DIST/latest.json" "$VERSION" "$RELEASE_BASE/rapp-$VERSION-$PLATFORM.zip" \
            "$(shasum -a 256 "$ZIP" | cut -d' ' -f1)" "$(stat -f %z "$ZIP")" "${RAPP_RELEASE_NOTES-}" \
            "$PLATFORM" "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    fi
    HEADLESS_OUT=''
    if [ -n "${HEADLESS_STASH-}" ]; then
        H=$DIST/$(basename "$HEADLESS_ARG")
        mv "$HEADLESS_STASH"/* "$DIST/"
        add_manifest_asset "$DIST/latest.json" linux-arm64-headless "$RELEASE_BASE/$(basename "$H")" \
            "$(shasum -a 256 "$H" | cut -d' ' -f1)" "$(stat -f %z "$H")"
        HEADLESS_OUT="\"$H\" \"${H%.tar.gz}-SHA256SUMS\""
    fi
    plutil -convert xml1 -o /dev/null "$DIST/latest.json"
    if [ -n "${RAPP_HOST_NOTE-}" ]; then echo "latest.json host: $RAPP_HOST_NOTE"; else echo "latest.json host: (none)"; fi
    echo "publish: gh release upload v$VERSION --repo wizlijun/rapp \"$ZIP\" \"$DIST/latest.json\" \"$PKG\" $APK_OUT $HEADLESS_OUT  (or gh release create v$VERSION … if the release does not exist yet)"
    rm -rf "$DIST/stage"
else
    echo "system-mode test pkg (not for release, no zip/latest.json): $PKG"
    rm -rf "$DIST/stage"
fi

echo "== done"
ls -lh "$DIST"
