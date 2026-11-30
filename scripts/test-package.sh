#!/bin/bash
# Tests for scripts/lib/sign-check.sh and the packaging scripts. Feeds recorded
# `security find-identity` / `codesign -d` text to the pure functions; never runs
# security, codesign or package-macos.sh. Last line: ALL OK.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/lib/sign-check.sh
source scripts/lib/release.sh

check() {
    local name=$1
    shift
    if ! "$@"; then
        echo "FAIL: $name" >&2
        exit 1
    fi
}
eq() { [ "$1" = "$2" ]; }
not() { ! "$@"; }

DEVID_SHA=1111111111111111111111111111111111111111
DEV_SHA=2222222222222222222222222222222222222222
DIST_SHA=3333333333333333333333333333333333333333
IDS_DEVID="  1) $DEVID_SHA \"Developer ID Application: X (T5G56DH47L)\""
IDS_DEV="  2) $DEV_SHA \"Apple Development: bruce lee (M753G3H4R8)\""
IDS_DIST="  3) $DIST_SHA \"Apple Distribution: Wuhan Fulin Technology Co., Ltd. (T5G56DH47L)\""
IDS_BOTH=$IDS_DEV$'\n'$IDS_DEVID$'\n'"     2 valid identities found"
IDS_DEV_ONLY=$IDS_DEV$'\n'"     1 valid identities found"
IDS_DIST_ONLY=$IDS_DIST$'\n'"     1 valid identities found"
IDS_ALL=$IDS_DIST$'\n'$IDS_DEV$'\n'$IDS_DEVID

check "pick prefers developer id" eq "$(pick_identity "$IDS_BOTH")" "devid $DEVID_SHA"
check "pick prefers developer id over distribution" eq "$(pick_identity "$IDS_ALL")" "devid $DEVID_SHA"
check "pick falls back to apple development" eq "$(pick_identity "$IDS_DEV_ONLY")" "dev $DEV_SHA"
check "pick with nothing is adhoc" eq "$(pick_identity "")" "adhoc -"
check "apple distribution alone is adhoc" eq "$(pick_identity "$IDS_DIST_ONLY")" "adhoc -"
check "apple distribution is skipped for apple development" eq "$(pick_identity "$IDS_DIST"$'\n'"$IDS_DEV")" "dev $DEV_SHA"
check "explicit empty RAPP_SIGN_APP forces adhoc" eq "$(pick_identity "$IDS_BOTH" set "")" "adhoc -"
check "explicit sha of a developer id is devid" eq "$(pick_identity "$IDS_BOTH" set "$DEVID_SHA")" "devid $DEVID_SHA"
check "explicit sha of apple development is custom" eq "$(pick_identity "$IDS_BOTH" set "$DEV_SHA")" "custom $DEV_SHA"
check "unset flag ignores the value" eq "$(pick_identity "$IDS_BOTH" unset "$DEV_SHA")" "devid $DEVID_SHA"

check "runtime for devid" grep -q -- '--options runtime' <(runtime_flags devid)
check "timestamp for devid" grep -q -- '--timestamp' <(runtime_flags devid)
for k in dev custom adhoc; do
    check "no runtime for $k" eq "$(runtime_flags "$k")" ""
done

DR_CDHASH='# designated => cdhash H"dee3c9aa11bb22cc33dd44ee55ff66778899aabb"'
DR_STABLE='designated => identifier "com.rapp.rapp" and anchor apple generic and certificate leaf[subject.CN] = "Apple Development: bruce lee (M753G3H4R8)" and certificate 1[field.1.2.840.113635.100.6.2.1] /* exists */'
check "cdhash dr detected" is_cdhash_dr "$DR_CDHASH"
check "stable dr is not cdhash" not is_cdhash_dr "$DR_STABLE"

CS_OUT=$'Executable=/x/rapp.app/Contents/MacOS/rapp-host\nIdentifier=com.rapp.host\nFormat=Mach-O thin (arm64)'
check "identifier parsed" eq "$(identifier_of "$CS_OUT")" "com.rapp.host"
check "expected ids" eq "$EXPECTED_IDS" "rapp-service:com.rapp.service rapp-hub:com.rapp.hub rapp-term:com.rapp.term rapp-center:com.rapp.center rapp-cli:com.rapp.cli rapp-host:com.rapp.host rapp-client:com.rapp.client"

CH=$(grep -n 'chown -R "$USER_NAME":staff "$APP"' scripts/pkg/postinstall | head -1 | cut -d: -f1 || true)
BS=$(grep -n 'launchctl bootstrap' scripts/pkg/postinstall | head -1 | cut -d: -f1 || true)
check "postinstall chowns before bootstrap" test -n "$CH" -a -n "$BS" -a "${CH:-999}" -lt "${BS:-0}"

check "package script has the adhoc gate" grep -q 'RAPP_ALLOW_ADHOC' scripts/package-macos.sh
check "package script sets identifiers" grep -q -- '-i com.rapp.service' scripts/package-macos.sh
# The literal above can match a comment; also require the executable signing loop.
signs_with_ids() {
    local code
    code=$(grep -v '^[[:space:]]*#' "$1")
    printf '%s\n' "$code" | grep -q 'for pair in \$EXPECTED_IDS' &&
        printf '%s\n' "$code" | grep -q -- '"\${SIGN\[@\]}" .*-i "\${pair#\*:}"'
}
check "signing loop passes -i from EXPECTED_IDS" signs_with_ids scripts/package-macos.sh
# Hardened runtime refuses Apple Events, without even a prompt, unless the responsible program (rapp-service, which
# starts rapp-term) carries this entitlement; the app's Info.plist gives the prompt its reason.
check "apple events entitlement file grants it" bash -c \
    '[ "$(/usr/libexec/PlistBuddy -c "Print :com.apple.security.automation.apple-events" scripts/apple-events.entitlements)" = true ]'
for b in rapp-service rapp-term; do
    check "$b gets apple events" eq "$(apple_events_entitlements "$b" /r)" "/r/scripts/apple-events.entitlements"
done
for b in rapp-hub rapp-center rapp-cli rapp-host rapp-client; do
    check "$b gets no apple events" eq "$(apple_events_entitlements "$b" /r)" ""
done
check "signing loop passes the apple events entitlement" bash -c \
    'code=$(grep -v "^[[:space:]]*#" scripts/package-macos.sh); grep -q "ent=\$(apple_events_entitlements \"\${pair%%:\*}\" \"\$ROOT\")" <<<"$code" && grep -qF "\${ent:+--entitlements \"\$ent\"} -i" <<<"$code"'
check "app says why it controls Terminal" bash -c \
    'plutil -extract NSAppleEventsUsageDescription raw -o - gui/macos/Runner/Info.plist | grep -q 终端'
check "postinstall waits for the old agent to leave" grep -q 'while launchctl print "gui/$USER_ID/$LABEL"' scripts/pkg/postinstall
check "package script builds and bundles rapp-cli" bash -c 'grep -q -- "-p rapp-cli" scripts/package-macos.sh && grep -q "release/rapp-cli \"\$APP/Contents/MacOS/\"" scripts/package-macos.sh'
check "postinstall links the rapp command" bash -c 'grep -q "^CLI=/usr/local/bin/rapp$" scripts/pkg/postinstall && grep -q "ln -sfn \"\$APP/Contents/MacOS/rapp-cli\" \"\$CLI\"" scripts/pkg/postinstall'
check "uninstall removes the link and the level" bash -c 'grep -q "rm -f /usr/local/bin/rapp" scripts/uninstall-macos.sh && grep -q "rapp/install-level" scripts/uninstall-macos.sh' 
check "postinstall writes no ssh settings" bash -c '! grep -q ProxyCommand scripts/pkg/postinstall' 
pkg_level=$(sed -n 's/^INSTALL_LEVEL=\([0-9]*\)$/\1/p' scripts/pkg/postinstall)
rust_level=$(sed -n 's/^pub const INSTALL_LEVEL: u32 = \([0-9]*\);$/\1/p' rust/update/src/lib.rs)
check "install level matches rapp_update" test -n "$pkg_level" -a "$pkg_level" = "$rust_level"
check "postinstall writes the level" grep -q 'echo "$INSTALL_LEVEL" > "/Library/Application Support/rapp/install-level"' scripts/pkg/postinstall
LV=$(grep -n 'install-level"$' scripts/pkg/postinstall | head -1 | cut -d: -f1 || true)
UC=$(grep -n '^USER_NAME=' scripts/pkg/postinstall | head -1 | cut -d: -f1 || true)
check "system steps run before the logged-in check" test -n "$LV" -a -n "$UC" -a "${LV:-999}" -lt "${UC:-0}"
check "postinstall retries bootstrap" grep -q 'for _ in 1 2 3 4 5; do launchctl bootstrap' scripts/pkg/postinstall
check "scripts parse" bash -c 'bash -n scripts/package-macos.sh && bash -n scripts/pkg/postinstall && bash -n scripts/lib/sign-check.sh'

check "release scripts parse" bash -c 'bash -n scripts/lib/release.sh'
check "default release base" grep -q 'wizlijun/rapp/releases/download/v\$VERSION' scripts/package-macos.sh
zip_after_verify() {
    local z v
    z=$(grep -n 'ditto -c -k --keepParent' scripts/package-macos.sh | head -1 | cut -d: -f1)
    v=$(grep -n 'codesign --verify --deep --strict' scripts/package-macos.sh | head -1 | cut -d: -f1)
    [ -n "$z" ] && [ -n "$v" ] && [ "$z" -gt "$v" ]
}
check "zip after verify" zip_after_verify

T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
manifest_ok() {
    local notes=$'一句"话"\n第二行\t\\ end' f=$T/l.json
    write_manifest "$f" 0.5.0 https://x/r.zip "$(printf 'a%.0s' $(seq 64))" 123 "$notes" 2026-11-20T08:00:00Z
    plutil -convert xml1 -o /dev/null "$f" &&
        [ "$(plutil -extract version raw -o - "$f")" = 0.5.0 ] &&
        [ "$(plutil -extract assets.macos-arm64.size raw -o - "$f")" = 123 ] &&
        [ "$(plutil -extract notes raw -o - "$f")" = "$notes" ]
}
check "manifest is valid json with escaped notes" manifest_ok
check "control chars are escaped" eq "$(json_escape $'a\001b')" 'a\u0001b'

A64=$(printf 'a%.0s' $(seq 64)); B64=$(printf 'b%.0s' $(seq 64))
manifest_android() {
    local f=$T/a.json
    write_manifest "$f" 0.5.0 https://x/r.zip "$A64" 123 "" 2026-11-20T08:00:00Z https://x/rapp-0.5.0-android-arm64.apk "$B64" 456
    plutil -convert xml1 -o /dev/null "$f" &&
        [ "$(plutil -extract assets.macos-arm64.size raw -o - "$f")" = 123 ] &&
        [ "$(plutil -extract assets.android-arm64.url raw -o - "$f")" = https://x/rapp-0.5.0-android-arm64.apk ] &&
        [ "$(plutil -extract assets.android-arm64.sha256 raw -o - "$f")" = "$B64" ] &&
        [ "$(plutil -extract assets.android-arm64.size raw -o - "$f")" = 456 ]
}
check "manifest carries android-arm64 when given" manifest_android
manifest_no_android() {
    local f=$T/n.json
    write_manifest "$f" 0.5.0 https://x/r.zip "$A64" 123 "" 2026-11-20T08:00:00Z
    cmp -s "$f" - <<EXPECT
{
  "version": "0.5.0",
  "published_at": "2026-11-20T08:00:00Z",
  "notes": "",
  "assets": {
    "macos-arm64": {
      "url": "https://x/r.zip",
      "sha256": "$A64",
      "size": 123
    }
  }
}
EXPECT
}
check "manifest without apk args is byte-for-byte what it was" manifest_no_android
mkdir -p "$T/apk"; printf x >"$T/apk/rapp-0.5.0-android-arm64.apk"; : >"$T/apk/rapp-0.5.1-android-arm64.apk"
printf x >"$T/apk/app-release.apk"
check "apk name and content ok" apk_asset_check "$T/apk/rapp-0.5.0-android-arm64.apk" 0.5.0
check "apk of another version refused" not apk_asset_check "$T/apk/rapp-0.5.0-android-arm64.apk" 0.5.1
check "empty apk refused" not apk_asset_check "$T/apk/rapp-0.5.1-android-arm64.apk" 0.5.1
check "apk of another name refused" not apk_asset_check "$T/apk/app-release.apk" 0.5.0
BADGE="package: name='com.rapphub.rapp' versionCode='127' versionName='0.15.71' platformBuildVersionName='16' compileSdkVersion='36'"
check "badging matches pubspec" apk_badging_check "$BADGE" 0.15.71 127
check "badging versionName mismatch refused" not apk_badging_check "$BADGE" 0.0.1 127
check "badging versionCode mismatch refused" not apk_badging_check "$BADGE" 0.15.71 9001
apk_copied_before_wipe() {
    local copy badge wipe
    copy=$(/usr/bin/grep -n 'APK_STASH' scripts/package-macos.sh | head -1 | cut -d: -f1)
    badge=$(/usr/bin/grep -n 'apk_badging_check' scripts/package-macos.sh | head -1 | cut -d: -f1)
    wipe=$(/usr/bin/grep -n 'rm -rf "\$DIST"' scripts/package-macos.sh | head -1 | cut -d: -f1)
    [ -n "$copy" ] && [ -n "$badge" ] && [ -n "$wipe" ] && [ "$copy" -lt "$wipe" ] && [ "$badge" -lt "$wipe" ]
}
check "package-macos stashes and checks the apk before wiping dist" apk_copied_before_wipe
apk_checks_guarded() {
    awk '
        /^[[:space:]]*if / { d++; if (!g && /APK_ARG|APK_STASH/) g = d }
        /APK_STASH/ && !g { print "unguarded APK_STASH, line " NR > "/dev/stderr"; bad = 1 }
        /^[[:space:]]*fi([[:space:];]|$)/ { if (g == d) g = 0; d-- }
        END { exit bad }
    ' scripts/package-macos.sh
}
check "every APK_STASH use is inside an if on APK_ARG or APK_STASH" apk_checks_guarded
mkdir -p "$T/apk/z/lib/arm64-v8a"
printf so >"$T/apk/z/lib/arm64-v8a/librapp_android.so"
(cd "$T/apk/z" && zip -q "$T/apk/plain.apk" lib/arm64-v8a/librapp_android.so)
printf so >"$T/apk/z/lib/arm64-v8a/librapp_speech_wx.so"
(cd "$T/apk/z" && zip -q "$T/apk/wx.apk" lib/arm64-v8a/librapp_android.so lib/arm64-v8a/librapp_speech_wx.so)
check "apk without wx passes" apk_no_wx_check "$T/apk/plain.apk"
check "apk with wx refused" not apk_no_wx_check "$T/apk/wx.apk"
check "apk that is not a zip refused" not apk_no_wx_check "$T/apk/rapp-0.5.0-android-arm64.apk"
check "apk_no_wx_check says why" bash -c 'source scripts/lib/release.sh; apk_no_wx_check "$1" 2>&1 | /usr/bin/grep -q "APK 里有微信离线语音，不能发"' _ "$T/apk/wx.apk"
wx_check_guarded() {
    # inside the APK_ARG guard (apk_checks_guarded covers placement), right after the name check
    local a w
    a=$(/usr/bin/grep -n 'apk_asset_check "\$APK_STASH"' scripts/package-macos.sh | head -1 | cut -d: -f1)
    w=$(/usr/bin/grep -n '^[[:space:]]*apk_no_wx_check "\$APK_STASH" || exit 1' scripts/package-macos.sh | head -1 | cut -d: -f1)
    [ -n "$a" ] && [ -n "$w" ] && [ "$w" = $((a + 1)) ]
}
check "package-macos refuses a wx apk" wx_check_guarded
stale_wx_removed_before_build() {
    local rm b
    rm=$(/usr/bin/grep -n '^rm -f "\$dst/librapp_speech_wx.so"' scripts/build-android.sh | head -1 | cut -d: -f1)
    b=$(/usr/bin/grep -n '"\$flutter" build apk' scripts/build-android.sh | head -1 | cut -d: -f1)
    [ -n "$rm" ] && [ -n "$b" ] && [ "$rm" -lt "$b" ]
}
check "build-android drops a stale wx library before every build" stale_wx_removed_before_build
check "build-android checks the official apk for wx" bash -c \
    '/usr/bin/grep -q "dexdump" scripts/build-android.sh && /usr/bin/grep -q "WxNative|SpeechHostWx" scripts/build-android.sh'
check "build-android puts the wx apk under dist/wx" /usr/bin/grep -q 'dist/wx/rapp-\$ver-wx-android-arm64.apk' scripts/build-android.sh
check "build-android parses" bash -n scripts/build-android.sh
check "package-macos stops when aapt2 is missing" /usr/bin/grep -q '\[ -x "\$AAPT2" \].*找不到 aapt2' scripts/package-macos.sh
aapt2_checked_before_use() {
    local chk use
    chk=$(/usr/bin/grep -n '找不到 aapt2' scripts/package-macos.sh | head -1 | cut -d: -f1)
    use=$(/usr/bin/grep -n 'dump badging' scripts/package-macos.sh | head -1 | cut -d: -f1)
    [ -n "$chk" ] && [ -n "$use" ] && [ "$chk" -lt "$use" ]
}
check "aapt2 is checked before it runs" aapt2_checked_before_use
apk_restore_wired() {
    /usr/bin/grep -q 'trap apk_restore EXIT' scripts/package-macos.sh &&
        [ "$(/usr/bin/grep -n 'trap apk_restore EXIT' scripts/package-macos.sh | head -1 | cut -d: -f1)" -lt "$(/usr/bin/grep -n 'rm -rf "\$DIST"' scripts/package-macos.sh | head -1 | cut -d: -f1)" ]
}
check "a failed run after the wipe puts the stashed apk back (trap set before the wipe)" apk_restore_wired
check "publish line prints APK_OUT" /usr/bin/grep -q 'publish: .*\$APK_OUT' scripts/package-macos.sh
check "APK_OUT names the android apk" /usr/bin/grep -q 'APK_OUT=.*android-arm64\.apk' scripts/package-macos.sh

echo "ALL OK"
