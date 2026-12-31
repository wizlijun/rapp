#!/bin/bash
# Tests for scripts/lib/sign-check.sh and the packaging scripts. Feeds recorded
# `security find-identity` / `codesign -d` text to the pure functions; never runs
# security, codesign or package-macos.sh. Runs postinstall, system-install.sh and uninstall-macos.sh only under a
# fake root with recording fakes for launchctl, chown, sudo and friends. Last line: ALL OK.
# KEEP_T=1 keeps the temp dir for a look after a failure.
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
check "expected ids" eq "$EXPECTED_IDS" "rapp-service:com.rapp.service rapp-hub:com.rapp.hub rapp-term:com.rapp.term rapp-center:com.rapp.center rapp-cli:com.rapp.cli rapp-host:com.rapp.host rapp-client:com.rapp.client rapp-daemon:com.rapp.daemon"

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
for b in rapp-hub rapp-center rapp-cli rapp-host rapp-client rapp-daemon; do
    check "$b gets no apple events" eq "$(apple_events_entitlements "$b" /r)" ""
done
check "signing loop passes the apple events entitlement" bash -c \
    'code=$(grep -v "^[[:space:]]*#" scripts/package-macos.sh); grep -q "ent=\$(apple_events_entitlements \"\${pair%%:\*}\" \"\$ROOT\")" <<<"$code" && grep -qF "\${ent:+--entitlements \"\$ent\"} -i" <<<"$code"'
# The prompt is in the name of the app bundle, so macOS also checks its main program (gui/macos/Runner): without the
# entitlement there, an app nobody has answered for yet (Ghostty) is refused at once and no prompt ever shows.
check "the app itself gets apple events" bash -c \
    '[ "$(/usr/libexec/PlistBuddy -c "Print :com.apple.security.automation.apple-events" gui/macos/Runner/Release.entitlements)" = true ]'
# 「汇报位置」 (pos report spec §7.2): under the hardened runtime the app needs the location entitlement, or macOS refuses
# without asking; the Info.plist gives the prompt its reason. Only while in use, never always.
for f in Release DebugProfile; do
    check "the app gets location ($f)" bash -c \
        '[ "$(/usr/libexec/PlistBuddy -c "Print :com.apple.security.personal-information.location" "gui/macos/Runner/$1.entitlements")" = true ]' _ "$f"
done
for key in NSLocationUsageDescription NSLocationWhenInUseUsageDescription; do
    check "the app says why it asks for location ($key)" bash -c \
        '[ -n "$(/usr/libexec/PlistBuddy -c "Print :$1" gui/macos/Runner/Info.plist)" ]' _ "$key"
done
check "the app never asks for location always" bash -c \
    '! /usr/libexec/PlistBuddy -c "Print :NSLocationAlwaysAndWhenInUseUsageDescription" gui/macos/Runner/Info.plist >/dev/null 2>&1'
ae_xml() { printf '<plist version="1.0"><dict><key>com.apple.security.device.audio-input</key><true/>%s</dict></plist>' "$1"; }
check "entitlements with apple events pass" grants_apple_events "$(ae_xml '<key>com.apple.security.automation.apple-events</key><true/>')"
check "entitlements without apple events fail" bash -c '. scripts/lib/sign-check.sh; ! grants_apple_events "$1"' _ "$(ae_xml '')"
check "apple events set to false fail" bash -c '. scripts/lib/sign-check.sh; ! grants_apple_events "$1"' _ "$(ae_xml '<key>com.apple.security.automation.apple-events</key><false/>')"
check "no entitlements at all fail" bash -c '. scripts/lib/sign-check.sh; ! grants_apple_events ""'
checks_signed_apple_events() {
    local code s v
    code=$(grep -v '^[[:space:]]*#' scripts/package-macos.sh)
    s=$(printf '%s\n' "$code" | grep -n -- '--entitlements gui/macos/Runner/Release.entitlements "$APP"' | head -1 | cut -d: -f1)
    v=$(printf '%s\n' "$code" | grep -n 'grants_apple_events "$(codesign -d --entitlements - --xml "$APP/Contents/MacOS/$bin"' | head -1 | cut -d: -f1)
    [ -n "$s" ] && [ -n "$v" ] && [ "$v" -gt "$s" ] && printf '%s\n' "$code" | grep -q '^for bin in rapp rapp-service rapp-term; do$'
}
check "package script checks apple events on the signed app" checks_signed_apple_events
check "app signed without get-task-allow (notarization refuses it)" bash -c 'grep -q "grep -q get-task-allow" scripts/package-macos.sh && ! grep -v "^[[:space:]]*#" scripts/package-macos.sh | grep -q -- "--preserve-metadata=entitlements \"\$APP\""'
check "Release.entitlements has no get-task-allow" bash -c '! grep -q get-task-allow gui/macos/Runner/Release.entitlements'
check "app says why it controls Terminal" bash -c \
    'plutil -extract NSAppleEventsUsageDescription raw -o - gui/macos/Runner/Info.plist | grep -q 终端'
check "postinstall waits for the old agent to leave" grep -q 'while launchctl print "gui/$USER_ID/$LABEL"' scripts/pkg/postinstall
check "package script builds and bundles rapp-cli" bash -c 'grep -q -- "-p rapp-cli" scripts/package-macos.sh && grep -q "release/rapp-cli \"\$APP/Contents/MacOS/\"" scripts/package-macos.sh'
check "postinstall links the rapp command" bash -c 'grep -q "^CLI=/usr/local/bin/rapp$" scripts/pkg/postinstall && grep -q "ln -sfn \"\$APP/Contents/MacOS/rapp-cli\" \"\$CLI\"" scripts/pkg/postinstall'
# (the fake-root uninstall run below checks they really go)
check "uninstall removes the link and the level" bash -c 'grep -q "rm -f \"\$R/usr/local/bin/rapp\"" scripts/uninstall-macos.sh && grep -q "SUPPORT/install-level" scripts/uninstall-macos.sh && grep -q "^SUPPORT=\"\$R/Library/Application Support/rapp\"" scripts/uninstall-macos.sh' 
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
trap '[ -n "${KEEP_T-}" ] || rm -rf "$T"' EXIT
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
    RAPP_HOST_NOTE= write_manifest "$f" 0.5.0 https://x/r.zip "$A64" 123 "" 2026-11-20T08:00:00Z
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
# RAPP_HOST_NOTE (reliability step 1 §5.2): the line for the Host goes into "host"; unset or empty, no "host" at all.
manifest_host() {
    local f=$T/host.json note=$'重装"巡检"技能'
    RAPP_HOST_NOTE=$note write_manifest "$f" 0.5.0 https://x/r.zip "$A64" 123 "" 2026-11-20T08:00:00Z https://x/rapp-0.5.0-android-arm64.apk "$B64" 456
    plutil -convert xml1 -o /dev/null "$f" &&
        [ "$(plutil -extract host raw -o - "$f")" = "$note" ] &&
        [ "$(plutil -extract version raw -o - "$f")" = 0.5.0 ] &&
        [ "$(plutil -extract assets.android-arm64.size raw -o - "$f")" = 456 ]
}
check "manifest carries the host line when RAPP_HOST_NOTE is set" manifest_host
manifest_no_host() {
    local f=$T/nohost.json
    RAPP_HOST_NOTE= write_manifest "$f" 0.5.0 https://x/r.zip "$A64" 123 "" 2026-11-20T08:00:00Z
    plutil -convert xml1 -o /dev/null "$f" && ! plutil -extract host raw -o - "$f" >/dev/null 2>&1
}
check "manifest has no host field when RAPP_HOST_NOTE is empty" manifest_no_host
check "package-windows writes host only when HostNote is set" bash -c 'grep -q "\[string\]\$HostNote = \$env:RAPP_HOST_NOTE" scripts/package-windows.ps1 && grep -q "^\$hostItem = if (\$HostNote)" scripts/package-windows.ps1 && grep -q "\"notes\": .*,\$hostItem$" scripts/package-windows.ps1'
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
# The headless Linux ARM64 package (headless design §6).
mkhl() { # <dir> <version> [<inner dir name>] [<drop>]: a package with its SHA256SUMS in <dir>
    local d=$1 v=$2 inner=${3:-rapp-$2-linux-arm64-headless} drop=${4:-} name="rapp-$2-linux-arm64-headless"
    rm -rf "$d/src" && mkdir -p "$d/src/$inner"
    for p in rapp-service rapp-term rapp-cli install.sh; do [ "$p" = "$drop" ] || printf x >"$d/src/$inner/$p"; done
    tar -czf "$d/$name.tar.gz" -C "$d/src" "$inner"
    (cd "$d" && shasum -a 256 "$name.tar.gz" >"$name-SHA256SUMS")
}
mkdir -p "$T/hl/ok" "$T/hl/sums" "$T/hl/inner" "$T/hl/miss"
mkhl "$T/hl/ok" 0.5.0
check "headless package ok" headless_asset_check "$T/hl/ok/rapp-0.5.0-linux-arm64-headless.tar.gz" 0.5.0
check "headless package of another version refused" not headless_asset_check "$T/hl/ok/rapp-0.5.0-linux-arm64-headless.tar.gz" 0.5.1
mkhl "$T/hl/sums" 0.5.0 && printf '%s  x\n' "$A64" >"$T/hl/sums/rapp-0.5.0-linux-arm64-headless-SHA256SUMS"
check "headless package with wrong SHA256SUMS refused" not headless_asset_check "$T/hl/sums/rapp-0.5.0-linux-arm64-headless.tar.gz" 0.5.0
mkhl "$T/hl/inner" 0.5.0 rapp-0.5.0-omarchy-x86_64
check "headless package with another inner dir refused" not headless_asset_check "$T/hl/inner/rapp-0.5.0-linux-arm64-headless.tar.gz" 0.5.0
mkhl "$T/hl/miss" 0.5.0 "" rapp-term
check "headless package missing rapp-term refused" not headless_asset_check "$T/hl/miss/rapp-0.5.0-linux-arm64-headless.tar.gz" 0.5.0
manifest_headless() {
    local f=$T/h.json before after
    write_manifest "$f" 0.5.0 https://x/r.zip "$A64" 123 "" 2026-11-20T08:00:00Z https://x/rapp-0.5.0-android-arm64.apk "$B64" 456
    before=$(plutil -extract assets.macos-arm64 json -o - "$f")$(plutil -extract assets.android-arm64 json -o - "$f")
    add_manifest_asset "$f" linux-arm64-headless https://x/rapp-0.5.0-linux-arm64-headless.tar.gz "$B64" 789
    after=$(plutil -extract assets.macos-arm64 json -o - "$f")$(plutil -extract assets.android-arm64 json -o - "$f")
    [ "$before" = "$after" ] &&
        [ "$(plutil -extract version raw -o - "$f")" = 0.5.0 ] &&
        [ "$(plutil -extract assets.linux-arm64-headless.url raw -o - "$f")" = https://x/rapp-0.5.0-linux-arm64-headless.tar.gz ] &&
        [ "$(plutil -extract assets.linux-arm64-headless.sha256 raw -o - "$f")" = "$B64" ] &&
        [ "$(plutil -extract assets.linux-arm64-headless.size raw -o - "$f")" = 789 ]
}
check "manifest gains linux-arm64-headless, macOS and android items unchanged" manifest_headless
headless_kept_before_wipe() {
    local check copy wipe add
    check=$(/usr/bin/grep -n 'headless_asset_check "\$HEADLESS_ARG"' scripts/package-macos.sh | head -1 | cut -d: -f1)
    copy=$(/usr/bin/grep -n 'cp "\$HEADLESS_ARG"' scripts/package-macos.sh | head -1 | cut -d: -f1)
    wipe=$(/usr/bin/grep -n 'rm -rf "\$DIST"' scripts/package-macos.sh | head -1 | cut -d: -f1)
    add=$(/usr/bin/grep -n 'add_manifest_asset "\$DIST/latest.json" linux-arm64-headless' scripts/package-macos.sh | head -1 | cut -d: -f1)
    [ -n "$check" ] && [ -n "$copy" ] && [ -n "$wipe" ] && [ -n "$add" ] && [ "$check" -lt "$wipe" ] && [ "$copy" -lt "$wipe" ] && [ "$add" -gt "$wipe" ]
}
check "package-macos checks and keeps the headless package before wiping dist" headless_kept_before_wipe
headless_units() {
    local s=scripts/linux-headless
    grep -qx 'KillMode=process' $s/rapp.service && grep -qx 'OnFailure=rapp-rollback.service' $s/rapp.service &&
        grep -qx 'Restart=always' $s/rapp.service && grep -qx 'StartLimitBurst=5' $s/rapp.service &&
        grep -qx 'User=@USER@' $s/rapp.service && grep -qx 'User=@USER@' $s/rapp-rollback.service &&
        for f in install.sh uninstall.sh rollback.sh rapp; do sh -n $s/$f || return 1; done
}
check "headless units keep terminals, roll back, never run as root" headless_units
headless_install_refuses_root() {
    # Not root here: it stops at the sudo check, or (as root) at the account check; never installs. It says so in
    # the installing person's language (LC_ALL / LC_MESSAGES / LANG; English when none of them is zh or ja).
    local l said
    for l in C:"Run it with sudo|root can't run the service" zh_CN.UTF-8:'要用 sudo 运行|不能用 root 当运行账号' \
        ja_JP.UTF-8:'sudo で実行してください|root では動かせません'; do
        said=${l#*:}
        LC_ALL=${l%%:*} sh scripts/linux-headless/install.sh --user root >"$T/hl/root.out" 2>&1 && return 1
        grep -qE "$said" "$T/hl/root.out" || return 1
    done
}
check "headless install.sh refuses to run without sudo or as root" headless_install_refuses_root
rollback_sh() {
    local r=$T/hl/rb
    rm -rf "$r" && mkdir -p "$r/0.5.0" "$r/0.5.1"
    printf '#!/bin/sh\n' >"$r/0.5.0/rapp-service" && chmod +x "$r/0.5.0/rapp-service"
    ln -s 0.5.1 "$r/current"
    sh scripts/linux-headless/rollback.sh "$r" 2>/dev/null && return 1 # no previous: stays failed
    ln -s 0.5.0 "$r/previous"
    [ "$(uname)" = Darwin ] && return 0 # BSD mv has no -T: the swap itself is run in the Linux containers
    sh scripts/linux-headless/rollback.sh "$r" >/dev/null &&
        [ "$(readlink "$r/current")" = 0.5.0 ] && [ "$(readlink "$r/previous")" = 0.5.1 ] && [ "$(cat "$r/rolled-back")" = 0.5.1 ]
}
check "rollback.sh refuses without a previous version" rollback_sh
mkdir -p "$T/apk/z/lib/arm64-v8a" "$T/apk/z/assets"
printf so >"$T/apk/z/lib/arm64-v8a/librapp_android.so"
printf so >"$T/apk/z/lib/arm64-v8a/librapp_speech_xasr.so"
(cd "$T/apk/z" && zip -q "$T/apk/official.apk" lib/arm64-v8a/librapp_android.so lib/arm64-v8a/librapp_speech_xasr.so)
printf model >"$T/apk/z/assets/model.xnet"
(cd "$T/apk/z" && zip -q "$T/apk/with-model.apk" lib/arm64-v8a/librapp_android.so assets/model.xnet)
rm -f "$T/apk/z/assets/model.xnet"
printf model >"$T/apk/z/assets/encoder.int8.onnx"
(cd "$T/apk/z" && zip -q "$T/apk/with-onnx.apk" lib/arm64-v8a/librapp_android.so assets/encoder.int8.onnx)
rm -f "$T/apk/z/assets/encoder.int8.onnx"
printf dict >"$T/apk/z/assets/dict.decoder.utf8.txt"
(cd "$T/apk/z" && zip -q "$T/apk/with-dict.apk" lib/arm64-v8a/librapp_android.so assets/dict.decoder.utf8.txt)
check "apk with the speech engine but no model files passes" apk_no_model_check "$T/apk/official.apk"
check "apk carrying .onnx model file refused" not apk_no_model_check "$T/apk/with-onnx.apk"
check "apk carrying .xnet model file refused" not apk_no_model_check "$T/apk/with-model.apk"
check "apk carrying dict.decoder.utf8.txt refused" not apk_no_model_check "$T/apk/with-dict.apk"
check "apk that is not a zip refused" not apk_no_model_check "$T/apk/rapp-0.5.0-android-arm64.apk"
check "apk_no_model_check says why" bash -c 'source scripts/lib/release.sh; apk_no_model_check "$1" 2>&1 | /usr/bin/grep -q "APK 里带了离线语音模型文件，不能发"' _ "$T/apk/with-model.apk"
model_check_guarded() {
    # inside the APK_ARG guard (apk_checks_guarded covers placement), right after the name check
    local a w
    a=$(/usr/bin/grep -n 'apk_asset_check "\$APK_STASH"' scripts/package-macos.sh | head -1 | cut -d: -f1)
    w=$(/usr/bin/grep -n '^[[:space:]]*apk_no_model_check "\$APK_STASH" || exit 1' scripts/package-macos.sh | head -1 | cut -d: -f1)
    [ -n "$a" ] && [ -n "$w" ] && [ "$w" = $((a + 1)) ]
}
check "package-macos refuses an apk with bundled speech models" model_check_guarded
stale_speech_removed_before_build() {
    local rm b
    rm=$(/usr/bin/grep -n '^rm -f "\$dst/librapp_speech_xasr.so"' scripts/build-android.sh | head -1 | cut -d: -f1)
    b=$(/usr/bin/grep -n '"\$flutter" build apk' scripts/build-android.sh | head -1 | cut -d: -f1)
    [ -n "$rm" ] && [ -n "$b" ] && [ "$rm" -lt "$b" ]
}
check "build-android drops a stale speech library before every build" stale_speech_removed_before_build
check "build-android checks the apk carries no speech model files" /usr/bin/grep -q 'dict\\.decoder\\.utf8\\.txt' scripts/build-android.sh
check "build-android checks system-only apk for offline speech classes" bash -c \
    '/usr/bin/grep -q "dexdump" scripts/build-android.sh && /usr/bin/grep -q "XasrNative|SpeechHostXasr|SpeechHostAuto" scripts/build-android.sh'
check "build-android defaults RAPP_SPEECH to xasr" /usr/bin/grep -q 'RAPP_SPEECH:-xasr' scripts/build-android.sh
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


# --- System mode (macOS system service design §4, §9): plists, postinstall switch, system-install.sh, uninstall.
DPL=scripts/pkg/system/com.rapp.daemon.plist
APL=scripts/pkg/system/com.rapp.service.plist
pl() { /usr/libexec/PlistBuddy -c "Print :$2" "$1" 2>/dev/null; }
check "daemon plist lints" plutil -lint -s "$DPL"
check "agent plist lints" plutil -lint -s "$APL"
check "daemon plist label" eq "$(pl "$DPL" Label)" com.rapp.daemon
check "daemon plist runs rapp-daemon daemon" eq "$(pl "$DPL" ProgramArguments:0) $(pl "$DPL" ProgramArguments:1)" "/Applications/rapp.app/Contents/MacOS/rapp-daemon daemon"
check "daemon plist has two arguments" not pl "$DPL" ProgramArguments:2
check "daemon plist RunAtLoad" eq "$(pl "$DPL" RunAtLoad)" true
check "daemon plist KeepAlive true" eq "$(pl "$DPL" KeepAlive)" true
check "daemon plist logs to /Library/Logs/rapp/daemon.log" eq "$(pl "$DPL" StandardErrorPath)" /Library/Logs/rapp/daemon.log
check "daemon plist names rApp" eq "$(pl "$DPL" AssociatedBundleIdentifiers:0) $(pl "$DPL" AssociatedBundleIdentifiers:1)" "com.rapphub.rapp com.rapp.rapp"
check "agent plist label" eq "$(pl "$APL" Label)" com.rapp.service
check "agent plist runs rapp-daemon agent" eq "$(pl "$APL" ProgramArguments:0) $(pl "$APL" ProgramArguments:1)" "/Applications/rapp.app/Contents/MacOS/rapp-daemon agent"
check "agent plist has two arguments" not pl "$APL" ProgramArguments:2
check "agent plist session types are exactly LoginWindow, Aqua" eq \
    "$(plutil -extract LimitLoadToSessionType json -o - "$APL")" '["LoginWindow","Aqua"]'
check "agent plist RunAtLoad" eq "$(pl "$APL" RunAtLoad)" true
check "agent plist KeepAlive is SuccessfulExit false only" eq "$(plutil -extract KeepAlive json -o - "$APL")" '{"SuccessfulExit":false}'
check "agent plist ProcessType Interactive" eq "$(pl "$APL" ProcessType)" Interactive
check "agent plist names rApp" eq "$(pl "$APL" AssociatedBundleIdentifiers:0) $(pl "$APL" AssociatedBundleIdentifiers:1)" "com.rapphub.rapp com.rapp.rapp"
check "agent plist opens no log itself" not pl "$APL" StandardErrorPath
check "agent plist opens no stdout log" not pl "$APL" StandardOutPath
for f in "$DPL" "$APL"; do
    check "$f does not abandon its process group" not pl "$f" AbandonProcessGroup
done
check "committed postinstall keeps system mode off" grep -qx 'SYSTEM_MODE=0' scripts/pkg/postinstall
check "system-install parses" bash -n scripts/pkg/system-install.sh
check "uninstall parses" bash -n scripts/uninstall-macos.sh

# Fake root: the postinstall's absolute paths are moved under $FR by sed (the same rewrite for the old and the new
# script), system-install.sh takes RAPP_ROOT, and every system command that would touch the real machine is a
# recording fake on PATH.
FR=$T/root
FK=$T/fake
CALLS=$T/calls
mkdir -p "$FK"
fake() { printf '#!/bin/bash\n%s\n' "$2" >"$FK/$1" && chmod +x "$FK/$1"; }
fake launchctl 'echo "launchctl $*" >>"$CALLS"; case $1 in print) exit 1 ;; bootstrap) exit "${FAKE_BOOTSTRAP_RC:-0}" ;; esac; exit 0'
fake chown 'echo "chown $*" >>"$CALLS"'
fake sudo 'echo "sudo $*" >>"$CALLS"; [ "$1" = -u ] && shift 2; exec "$@"'
fake open 'echo "open $*" >>"$CALLS"'
fake sleep ':'
fake stat 'if [ "$*" = "-f %Su /dev/console" ]; then echo "$FAKE_CONSOLE"; else exec /usr/bin/stat "$@"; fi'
fake id 'if [ "$1" = -u ] && [ $# = 2 ]; then case $2 in root) echo 0 ;; _www) echo 70 ;; alice) echo 501 ;; bob) echo 502 ;; carol) echo 503 ;; mallory) echo 504 ;; *) exit 1 ;; esac; exit 0; fi; exec /usr/bin/id "$@"'
# -read gives the console user's home; -list gives every account, system ones and one whose home is gone included.
# find: the files here belong to whoever runs the test, so `-user <uid>` for a fake uid listed in FAKE_MINE
# (default: alice's and bob's) is asked about the real uid instead, and any other uid about one nobody has.
fake find 'echo "find $*" >>"$CALLS"; a=(); for x in "$@"; do if [ "${a[${#a[@]}-1]:-}" = -user ]; then case " ${FAKE_MINE-501 502} " in *" $x "*) x=$(/usr/bin/id -u) ;; *) x=99999 ;; esac; fi; a+=("$x"); done; exec /usr/bin/find "${a[@]}"'
fake dscl 'if [ "$2" = -list ]; then U=$(dirname "$FAKE_HOME"); printf "%s\n" "_www /Library/WebServer" "root /var/root" "alice $U/alice" "bob $U/bob" "carol $U/carol" "mallory $U/mallory"; else echo "NFSHomeDirectory: $FAKE_HOME"; fi'
mkroot() {
    rm -rf "$FR" && : >"$CALLS"
    mkdir -p "$FR/Applications/rapp.app/Contents/MacOS" "$FR/Applications/rapp.app/Contents/Resources/launchd" \
        "$FR/usr/local/bin" "$FR/etc/ssh/ssh_config.d" "$FR/Users/alice/Library/LaunchAgents" "$FR/Library"
    : >"$FR/Applications/rapp.app/Contents/MacOS/rapp-cli"
    cp scripts/pkg/system/*.plist "$FR/Applications/rapp.app/Contents/Resources/launchd/" 2>/dev/null || true
    echo old >"$FR/etc/ssh/ssh_config.d/rapp.conf"
}
# stage_post <postinstall source> <dir>: the rewritten postinstall (and system-install.sh) in <dir>.
stage_post() {
    mkdir -p "$2"
    sed -e "s#/Applications/#$FR/Applications/#g" -e "s#/usr/local/bin#$FR/usr/local/bin#g" \
        -e "s#\"/Library/#\"$FR/Library/#g" -e "s#/etc/ssh/#$FR/etc/ssh/#g" "$1" >"$2/postinstall"
    cp scripts/pkg/system-install.sh "$2/" 2>/dev/null || true
}
run_post() { # <dir> <console user> [env…]
    local d=$1 u=$2
    shift 2
    env PATH="$FK:$PATH" CALLS="$CALLS" FAKE_CONSOLE="$u" FAKE_HOME="$FR/Users/alice" RAPP_ROOT="$FR" "$@" \
        /bin/bash "$d/postinstall" >"$T/post.out" 2>&1
}
snapshot() {
    (cd "$FR" && find . -print | LC_ALL=C sort | while IFS= read -r p; do
        if [ -L "$p" ]; then
            echo "L $p -> $(readlink "$p")"
        elif [ -d "$p" ]; then
            echo "D $(/usr/bin/stat -f %Lp "$p") $p"
        else echo "F $(/usr/bin/stat -f %Lp "$p") $p $(shasum -a 256 <"$p" | cut -c1-64)"; fi
    done)
    echo "-- calls"
    cat "$CALLS"
}

# SYSTEM_MODE=0 must do exactly what the postinstall did before system mode existed. 544012a5 is the branch base;
# move it forward only when user mode is changed on purpose.
BASE_POST=544012a5
if git cat-file -e "$BASE_POST:scripts/pkg/postinstall" 2>/dev/null; then
    git show "$BASE_POST:scripts/pkg/postinstall" >"$T/old-postinstall"
    for who in root alice; do
        mkroot && stage_post "$T/old-postinstall" "$T/s-old" && run_post "$T/s-old" "$who"
        snapshot >"$T/snap-old"
        mkroot && stage_post scripts/pkg/postinstall "$T/s-new" && run_post "$T/s-new" "$who"
        snapshot >"$T/snap-new"
        check "SYSTEM_MODE=0 postinstall ($who at the console) leaves the same files and calls as before" \
            diff "$T/snap-old" "$T/snap-new"
    done
    check "the user-mode run did write the user plist (fake root works)" test -f "$FR/Users/alice/Library/LaunchAgents/com.rapp.service.plist"
else
    echo "skip: $BASE_POST not in this clone, user-mode postinstall not compared"
fi

# system_mode_on <in> <out>: the flip package-macos.sh does for RAPP_PKG_SYSTEM=1.
check "system_mode_on flips the switch" bash -c 'source scripts/lib/release.sh && system_mode_on scripts/pkg/postinstall "$1" && grep -qx SYSTEM_MODE=1 "$1" && ! grep -q "^SYSTEM_MODE=0" "$1"' _ "$T/flipped"
printf '#!/bin/bash\nSYSTEM_MODE=00\n' >"$T/noswitch"
check "system_mode_on fails when there is no switch to flip" not bash -c 'source scripts/lib/release.sh && system_mode_on "$1" "$2" 2>/dev/null' _ "$T/noswitch" "$T/flipped2"

SUP="$FR/Library/Application Support/rapp"
sys_run() { # <console user> [env…]
    local u=$1
    shift
    rm -rf "$T/s-sys"
    stage_post "$T/flipped" "$T/s-sys"
    run_post "$T/s-sys" "$u" "$@"
}
# Someone at the console, an old user-mode install present, a support dir someone could write.
mkroot
echo old >"$FR/Users/alice/Library/LaunchAgents/com.rapp.service.plist"
mkdir -p "$SUP" && chmod 0777 "$SUP"
check "system postinstall succeeds" sys_run alice
check "system: daemon plist installed" cmp -s "$FR/Library/LaunchDaemons/com.rapp.daemon.plist" "$DPL"
check "system: agent plist installed" cmp -s "$FR/Library/LaunchAgents/com.rapp.service.plist" "$APL"
check "system: plists are 0644" eq "$(/usr/bin/stat -f %Lp "$FR/Library/LaunchDaemons/com.rapp.daemon.plist" "$FR/Library/LaunchAgents/com.rapp.service.plist" | tr '\n' ' ')" "644 644 "
check "system: plists given to root:wheel" bash -c 'grep -qx "chown root:wheel $1/LaunchDaemons/.*com.rapp.daemon.plist.*" "$2" && grep -qx "chown root:wheel $1/LaunchAgents/.*com.rapp.service.plist.*" "$2"' _ "$FR/Library" "$CALLS"
check "system: owner file in the format owner.rs reads" eq "$(cat "$SUP/owner")" $'uid=501\nname=alice'
check "system: owner file 0644" eq "$(/usr/bin/stat -f %Lp "$SUP/owner")" 644
check "system: owner given to root:wheel" grep -q "^chown root:wheel $SUP/.owner" "$CALLS"
check "system: no temp owner left" test ! -e "$SUP/.owner.tmp"
check "system: support dir made 0755" eq "$(/usr/bin/stat -f %Lp "$SUP")" 755
check "system: support dir given to root:wheel" grep -qx "chown root:wheel $SUP" "$CALLS"
check "system: log dir 0755" eq "$(/usr/bin/stat -f %Lp "$FR/Library/Logs/rapp")" 755
check "system: log dir given to root:wheel" grep -qx "chown root:wheel $FR/Library/Logs/rapp" "$CALLS"
check "system: app given to root" grep -qx "chown -R root:wheel $FR/Applications/rapp.app" "$CALLS"
check "system: app never given to the user" not grep -q 'chown.*alice' "$CALLS"
check "system: old user plist removed" test ! -e "$FR/Users/alice/Library/LaunchAgents/com.rapp.service.plist"
check "system: no user log dir or plist written" test ! -e "$FR/Users/alice/Library/Logs/rapp"
check "system: install level written" eq "$(cat "$SUP/install-level")" 1
check "system: old daemon booted out" grep -qx 'launchctl bootout system/com.rapp.daemon' "$CALLS"
check "system: old user agent booted out" grep -qx 'launchctl bootout gui/501/com.rapp.service' "$CALLS"
check "system: daemon bootstrapped" grep -qx "launchctl bootstrap system $FR/Library/LaunchDaemons/com.rapp.daemon.plist" "$CALLS"
check "system: agent bootstrapped for the console user" grep -qx "launchctl bootstrap gui/501 $FR/Library/LaunchAgents/com.rapp.service.plist" "$CALLS"
check "system: GUI opened for the console user" grep -q "launchctl asuser 501 sudo -u alice open $FR/Applications/rapp.app" "$CALLS"
order_ok() {
    local bo bs
    bo=$(grep -n 'bootout system/com.rapp.daemon' "$CALLS" | head -1 | cut -d: -f1)
    bs=$(grep -n 'bootstrap system' "$CALLS" | head -1 | cut -d: -f1)
    [ -n "$bo" ] && [ -n "$bs" ] && [ "$bo" -lt "$bs" ]
}
check "system: bootout before bootstrap" order_ok
check "system: CLI link made" eq "$(readlink "$FR/usr/local/bin/rapp")" "$FR/Applications/rapp.app/Contents/MacOS/rapp-cli"
check "system: install again works" sys_run alice
check "system: install again keeps one owner" eq "$(cat "$SUP/owner")" $'uid=501\nname=alice'

# Nobody at the console: no owner guessed, no user domain touched, the daemon still goes in.
mkroot
check "system postinstall with nobody logged in succeeds" sys_run root
check "system/nobody: no owner written" test ! -e "$SUP/owner"
check "system/nobody: daemon bootstrapped" grep -qx "launchctl bootstrap system $FR/Library/LaunchDaemons/com.rapp.daemon.plist" "$CALLS"
check "system/nobody: no gui domain touched" not grep -q 'gui/' "$CALLS"
check "system/nobody: install level written" test -f "$SUP/install-level"

# A failed bootstrap: the level must not be written.
mkroot
mkdir -p "$SUP" && echo 1 >"$SUP/install-level"
check "system postinstall fails when launchd refuses" not sys_run alice FAKE_BOOTSTRAP_RC=5
check "system/failed: earlier install level removed" test ! -e "$SUP/install-level"

# A support dir that is a symlink is replaced by a real directory (the daemon refuses symlinks).
mkroot
mkdir -p "$FR/Library/Application Support" "$T/elsewhere"
ln -s "$T/elsewhere" "$SUP"
check "system postinstall over a symlinked support dir" sys_run alice
check "system/symlink: support dir is a real dir" test -d "$SUP" -a ! -L "$SUP"
check "system/symlink: nothing written through the link" test ! -e "$T/elsewhere/owner"

# Old per-user agents in every home, not only the console user's: alice at the console, bob not; carol's home is
# gone; mallory's LaunchAgents is a symlink, so it is left alone.
mkroot
mkdir -p "$FR/Users/bob/Library/LaunchAgents" "$FR/Users/mallory/Library" "$T/mallory-la"
echo old >"$FR/Users/alice/Library/LaunchAgents/com.rapp.service.plist"
echo old >"$FR/Users/bob/Library/LaunchAgents/com.rapp.service.plist"
echo old >"$T/mallory-la/com.rapp.service.plist"
ln -s "$T/mallory-la" "$FR/Users/mallory/Library/LaunchAgents"
check "system/all users: postinstall succeeds" sys_run alice
check "system/all users: console user's old plist removed" test ! -e "$FR/Users/alice/Library/LaunchAgents/com.rapp.service.plist"
check "system/all users: other user's old plist removed" test ! -e "$FR/Users/bob/Library/LaunchAgents/com.rapp.service.plist"
check "system/all users: console user's agent booted out" grep -qx 'launchctl bootout gui/501/com.rapp.service' "$CALLS"
check "system/all users: other user's agent booted out" grep -qx 'launchctl bootout gui/502/com.rapp.service' "$CALLS"
check "system/all users: symlinked LaunchAgents not followed" test -e "$T/mallory-la/com.rapp.service.plist"
check "system/all users: symlinked LaunchAgents logged" grep -q 'mallory' "$T/post.out"
check "system/all users: no system account touched" not grep -Eq 'gui/(0|70)/' "$CALLS"
check "system/all users: agent bootstrapped only for the console user" eq "$(grep -c '^launchctl bootstrap gui/' "$CALLS")" 1
check "system/all users: old plists deleted by find, not following links" grep -q "^find -P $FR/Users/bob/Library/LaunchAgents .*-type f -user 502 -delete" "$CALLS"

# An old plist swapped for a symlink, or one that is not the home's user's own, is left alone (no rm of a path the
# user can change under us).
mkroot
mkdir -p "$FR/Users/bob/Library/LaunchAgents" "$FR/Users/carol"
echo keep >"$T/bob-target"
ln -s "$T/bob-target" "$FR/Users/bob/Library/LaunchAgents/com.rapp.service.plist"
echo old >"$FR/Users/alice/Library/LaunchAgents/com.rapp.service.plist"
check "system/not theirs: postinstall succeeds" sys_run alice FAKE_MINE=502
check "system/not theirs: symlinked plist left" test -L "$FR/Users/bob/Library/LaunchAgents/com.rapp.service.plist"
check "system/not theirs: symlink target untouched" eq "$(cat "$T/bob-target")" keep
check "system/not theirs: a plist the user does not own is left" test -e "$FR/Users/alice/Library/LaunchAgents/com.rapp.service.plist"
check "system/not theirs: what was left is logged" grep -q 'left .*alice.*com.rapp.service.plist' "$T/post.out"

# A system account at the console (uid < 501): like nobody there — no gui domain, no GUI opened, no owner.
mkroot
check "system/_www at console: postinstall succeeds" sys_run _www
check "system/_www at console: no gui domain touched" not grep -q 'gui/' "$CALLS"
check "system/_www at console: GUI not opened" not grep -q 'open ' "$CALLS"
check "system/_www at console: no owner written" test ! -e "$SUP/owner"

check "package script builds rapp-daemon" bash -c 'grep -q -- "-p rapp-svc-macos" scripts/package-macos.sh && grep -q "release/rapp-daemon" scripts/package-macos.sh'
check "package script ships the launchd plists" grep -q 'scripts/pkg/system/\*\.plist "\$APP/Contents/Resources/launchd/"' scripts/package-macos.sh
check "package script stages the pkg scripts" bash -c 'grep -q -- "--scripts \"\$PKG_SCRIPTS\"" scripts/package-macos.sh && grep -q "system-install.sh" scripts/package-macos.sh'
check "package script flips the switch only for RAPP_PKG_SYSTEM=1" grep -q 'system_mode_on scripts/pkg/postinstall "\$PKG_SCRIPTS/postinstall"' scripts/package-macos.sh
check "system-test pkg is named so" grep -q 'rapp-\$VERSION-\$PLATFORM-system-test.pkg' scripts/package-macos.sh
check "release pkg carries platform suffix" grep -q 'PKG=\$DIST/rapp-\$VERSION-\$PLATFORM.pkg' scripts/package-macos.sh
check "package-macos does not build dmg" not grep -q 'hdiutil' scripts/package-macos.sh
manifest_x86_64() {
    local f=$T/x64.json
    write_manifest "$f" 0.5.0 https://x/rapp-0.5.0-macos-arm64.zip "$A64" 123 "" macos-arm64 2026-11-20T08:00:00Z https://x/rapp-0.5.0-android-arm64.apk "$B64" 456
    add_manifest_asset "$f" macos-x86_64 https://x/rapp-0.5.0-macos-x86_64.zip "$A64" 789
    plutil -convert xml1 -o /dev/null "$f" &&
        [ "$(plutil -extract assets.macos-arm64.size raw -o - "$f")" = 123 ] &&
        [ "$(plutil -extract assets.macos-x86_64.url raw -o - "$f")" = https://x/rapp-0.5.0-macos-x86_64.zip ] &&
        [ "$(plutil -extract assets.macos-x86_64.size raw -o - "$f")" = 789 ] &&
        [ "$(plutil -extract assets.android-arm64.size raw -o - "$f")" = 456 ]
}
check "add_manifest_asset adds macos-x86_64 beside macos-arm64 and android-arm64" manifest_x86_64
check "package-macos rejects invalid RAPP_ARCH" bash -c 'RAPP_ARCH=ppc64 scripts/package-macos.sh 2>&1 | grep -q "RAPP_ARCH is arm64 or x86_64"'
no_manifest_in_system_mode() {
    # every write_manifest / ditto zip sits inside the `if [ "$SYSTEM_PKG" != 1 ]` block
    awk '
        /^[[:space:]]*if / { d++; if (!g && /SYSTEM_PKG" != 1/) g = d }
        /write_manifest|ditto -c -k/ && !g { print "unguarded line " NR > "/dev/stderr"; bad = 1 }
        /^[[:space:]]*fi([[:space:];]|$)/ { if (g == d) g = 0; d-- }
        END { exit bad }
    ' scripts/package-macos.sh
}
check "system-test build writes no zip or latest.json" no_manifest_in_system_mode

check "uninstall removes owner, update-url, previous, cache, logs" bash -c 'for w in owner update-url previous cache /Library/Logs/rapp; do grep -q -- "$w" scripts/uninstall-macos.sh || exit 1; done'
check "uninstall keeps the data root" not grep -q 'rm -rf "\$HOME/rapp"' scripts/uninstall-macos.sh

# Uninstall in the fake root, after a system install, twice.
fake pkill 'echo "pkill $*" >>"$CALLS"'
fake pkgutil 'echo "pkgutil $*" >>"$CALLS"'
fake ps 'echo "501 /System/Library/CoreServices/loginwindow.app/Contents/MacOS/loginwindow"; echo "0 /System/Library/CoreServices/loginwindow.app/Contents/MacOS/loginwindow"; echo "501 /bin/zsh"'
mkroot
sys_run alice
mkdir -p "$SUP/previous/rapp.app" "$SUP/cache/update" "$FR/Users/alice/rapp"
echo u >"$SUP/update-url"
echo log >"$FR/Library/Logs/rapp/daemon.log"
un_run() { env PATH="$FK:$PATH" CALLS="$CALLS" HOME="$FR/Users/alice" RAPP_ROOT="$FR" /bin/bash scripts/uninstall-macos.sh >"$T/un.out" 2>&1; }
: >"$CALLS"
check "uninstall runs" un_run
for p in "$FR/Applications/rapp.app" "$FR/usr/local/bin/rapp" "$FR/Library/LaunchDaemons/com.rapp.daemon.plist" \
    "$FR/Library/LaunchAgents/com.rapp.service.plist" "$SUP/owner" "$SUP/update-url" "$SUP/previous" "$SUP/cache" \
    "$SUP/install-level" "$FR/Library/Logs/rapp"; do
    check "uninstall removes ${p#"$FR"}" test ! -e "$p" -a ! -L "$p"
done
check "uninstall keeps the data root" test -d "$FR/Users/alice/rapp"
check "uninstall boots out the daemon (fake)" grep -q 'launchctl bootout system/com.rapp.daemon' "$CALLS"
check "uninstall boots out the logged-in user's agent" grep -q 'launchctl bootout gui/501/com.rapp.service' "$CALLS"
check "uninstall runs twice" un_run

# --- Follow the screen (login-window spec): the screen-only plists, screen-install.sh, its packaging.
SDP=scripts/pkg/system/com.rapp.screen-daemon.plist
SAP=scripts/pkg/system/com.rapp.screen-agent.plist
check "screen daemon plist lints" plutil -lint -s "$SDP"
check "screen agent plist lints" plutil -lint -s "$SAP"
check "screen daemon plist label" eq "$(pl "$SDP" Label)" com.rapp.screen-daemon
check "screen daemon plist runs daemon --screen-only" eq \
    "$(pl "$SDP" ProgramArguments:0) $(pl "$SDP" ProgramArguments:1) $(pl "$SDP" ProgramArguments:2)" \
    "/Applications/rapp.app/Contents/MacOS/rapp-daemon daemon --screen-only"
check "screen daemon plist has three arguments" not pl "$SDP" ProgramArguments:3
check "screen daemon plist KeepAlive true" eq "$(pl "$SDP" KeepAlive)" true
check "screen daemon plist logs apart from the full daemon" eq "$(pl "$SDP" StandardErrorPath)" /Library/Logs/rapp/screen-daemon.log
check "screen agent plist label" eq "$(pl "$SAP" Label)" com.rapp.screen-agent
check "screen agent plist runs agent --hand-only" eq \
    "$(pl "$SAP" ProgramArguments:0) $(pl "$SAP" ProgramArguments:1) $(pl "$SAP" ProgramArguments:2)" \
    "/Applications/rapp.app/Contents/MacOS/rapp-daemon agent --hand-only"
check "screen agent plist session types are LoginWindow, Aqua" eq \
    "$(plutil -extract LimitLoadToSessionType json -o - "$SAP")" '["LoginWindow","Aqua"]'
check "screen agent plist KeepAlive is SuccessfulExit false only" eq "$(plutil -extract KeepAlive json -o - "$SAP")" '{"SuccessfulExit":false}'
check "screen-install parses" bash -n scripts/pkg/screen-install.sh
check "package script puts screen-install.sh into Resources" grep -q 'scripts/pkg/screen-install.sh' scripts/package-macos.sh
check "committed postinstall still keeps system mode off" grep -qx 'SYSTEM_MODE=0' scripts/pkg/postinstall
check "uninstall handles the screen jobs" bash -c 'grep -q com.rapp.screen-daemon scripts/uninstall-macos.sh && grep -q com.rapp.screen-agent scripts/uninstall-macos.sh'

scr() { # <action> <user>: screen-install.sh in the fake root
    env PATH="$FK:$PATH" CALLS="$CALLS" RAPP_ROOT="$FR" /bin/bash scripts/pkg/screen-install.sh "$1" "$FR/Applications/rapp.app" "${2-}" >"$T/scr.out" 2>&1
}
SDF="$FR/Library/LaunchDaemons/com.rapp.screen-daemon.plist"
SAF="$FR/Library/LaunchAgents/com.rapp.screen-agent.plist"
mkroot
check "screen install succeeds" scr install alice
check "screen: owner file written" eq "$(cat "$SUP/owner")" $'uid=501\nname=alice'
check "screen: daemon plist installed 0644" bash -c 'cmp -s "$1" "$2" && [ "$(/usr/bin/stat -f %Lp "$1")" = 644 ]' _ "$SDF" "$SDP"
check "screen: agent plist installed 0644" bash -c 'cmp -s "$1" "$2" && [ "$(/usr/bin/stat -f %Lp "$1")" = 644 ]' _ "$SAF" "$SAP"
check "screen: plists given to root:wheel" bash -c 'grep -q "chown root:wheel .*com.rapp.screen-daemon.plist" "$1" && grep -q "chown root:wheel .*com.rapp.screen-agent.plist" "$1"' _ "$CALLS"
check "screen: daemon bootstrapped" grep -qx "launchctl bootstrap system $SDF" "$CALLS"
check "screen: agent bootstrapped for the logged-in uid" grep -qx "launchctl bootstrap gui/501 $SAF" "$CALLS"
check "screen: no agent for root's session" not grep -q 'bootstrap gui/0 ' "$CALLS"
check "screen: full-mode jobs untouched" not grep -q 'com.rapp.daemon\|com.rapp.service' "$CALLS"
check "screen: no install level written" test ! -e "$SUP/install-level"
check "screen install stops the login window's agent by name" grep -qx "pkill -f rapp-daemon agent --hand-only" "$CALLS"
check "screen install runs twice" scr install alice
check "screen uninstall succeeds" scr uninstall
check "screen: plists removed" test ! -e "$SDF" -a ! -e "$SAF"
check "screen: owner removed when full mode is not there" test ! -e "$SUP/owner"
check "screen uninstall boots out daemon and agent" bash -c 'grep -qx "launchctl bootout system/com.rapp.screen-daemon" "$1" && grep -qx "launchctl bootout gui/501/com.rapp.screen-agent" "$1"' _ "$CALLS"
check "screen uninstall stops the login window's agent by name" bash -c '[ "$(grep -cx "pkill -f rapp-daemon agent --hand-only" "$1")" -ge 2 ]' _ "$CALLS"
check "screen uninstall gives the app back to the owner" grep -qx "chown -R alice:staff $FR/Applications/rapp.app" "$CALLS"
check "screen uninstall runs twice" scr uninstall
mkroot
mkdir -p "$FR/Library/LaunchDaemons" && echo x >"$FR/Library/LaunchDaemons/com.rapp.daemon.plist"
check "screen install refuses next to the full daemon" not scr install alice
check "screen refusal names it" grep -q 'com.rapp.daemon' "$T/scr.out"
check "screen refusal installs nothing" test ! -e "$SDF" -a ! -e "$SAF" -a ! -e "$SUP/owner"
mkdir -p "$SUP" && echo n >"$SUP/owner"
check "screen uninstall runs beside the full daemon" scr uninstall
check "screen uninstall keeps owner for full mode" test -e "$SUP/owner"
check "screen uninstall beside the full daemon keeps the app root's" not grep -q 'chown -R .*:staff' "$CALLS"
mkroot
check "screen install refuses a system account as owner" not scr install _www
check "screen install refuses no owner" not scr install ""
check "screen install refuses a missing app" not bash -c 'env PATH="$1:$PATH" CALLS="$2" RAPP_ROOT="$3" /bin/bash scripts/pkg/screen-install.sh install "$3/nope" alice' _ "$FK" "$CALLS" "$FR"

# The pkg again while "follow the screen" is installed (user-mode postinstall): the app stays root's, the screen jobs
# restart from it for the recorded owner, and the user's own agent is set up as before.
SCREEN_RES="$FR/Applications/rapp.app/Contents/Resources"
for who in alice root; do
    mkroot
    scr install alice
    cp scripts/pkg/screen-install.sh "$SCREEN_RES/"
    : >"$CALLS"
    rm -rf "$T/s-scr" && stage_post scripts/pkg/postinstall "$T/s-scr"
    check "screen/postinstall ($who at the console) succeeds" run_post "$T/s-scr" "$who"
    check "screen/postinstall ($who): app made root's" grep -qx "chown -R root:wheel $FR/Applications/rapp.app" "$CALLS"
    check "screen/postinstall ($who): app never given to a user" not grep -q 'chown -R .*:staff' "$CALLS"
    check "screen/postinstall ($who): screen daemon restarted" grep -qx "launchctl bootstrap system $SDF" "$CALLS"
    check "screen/postinstall ($who): owner kept" eq "$(cat "$SUP/owner")" $'uid=501
name=alice'
    check "screen/postinstall ($who): no failure said" not grep -q 'screen-install.sh failed' "$T/post.out"
    if [ "$who" = alice ]; then
        check "screen/postinstall (alice): her own agent still set up" \
            grep -qx "launchctl bootstrap gui/501 $FR/Users/alice/Library/LaunchAgents/com.rapp.service.plist" "$CALLS"
    fi
done
# A broken owner file: the screen jobs cannot be set up again, but the app still stays root's.
mkroot
scr install alice
cp scripts/pkg/screen-install.sh "$SCREEN_RES/"
echo junk >"$SUP/owner"
: >"$CALLS"
rm -rf "$T/s-scr" && stage_post scripts/pkg/postinstall "$T/s-scr"
check "screen/postinstall without an owner still succeeds" run_post "$T/s-scr" alice
check "screen/postinstall without an owner keeps the app root's" bash -c \
    'grep -qx "chown -R root:wheel $2" "$1" && ! grep -q "chown -R .*:staff" "$1"' _ "$CALLS" "$FR/Applications/rapp.app"
check "screen/postinstall without an owner says so" grep -q 'screen-install.sh failed' "$T/post.out"

# Full system mode refuses to go in beside the screen install.
mkroot
mkdir -p "$FR/Library/LaunchDaemons" && echo x >"$SDF"
check "system install refuses beside the screen install" not sys_run alice
check "system refusal names it" grep -q 'com.rapp.screen-daemon' "$T/post.out"
check "system refusal installs nothing" test ! -e "$FR/Library/LaunchDaemons/com.rapp.daemon.plist" -a ! -e "$SUP/owner"
check "system refusal leaves the app alone" not grep -q 'chown' "$CALLS"

# The round table's window that rapp.app carries (rt-mac-pack spec §3): only its public build gets in.
RT=$T/rt/rapp-roundtable.app
mkrt() {
    rm -rf "$T/rt" && mkdir -p "$RT/Contents/MacOS" "$RT/Contents/Resources/default" "$RT/Contents/Resources/theme"
    plutil -create xml1 "$RT/Contents/Info.plist"
    plutil -insert CFBundleIdentifier -string app.rapp.roundtable "$RT/Contents/Info.plist"
    plutil -insert CFBundleShortVersionString -string 0.1.0 "$RT/Contents/Info.plist"
    printf '#!/bin/sh\n' >"$RT/Contents/MacOS/rapp-roundtable" && chmod +x "$RT/Contents/MacOS/rapp-roundtable"
    echo '{"public": true, "commit": "bd98f71"}' >"$RT/Contents/Resources/rapp-public.json"
    printf idle >"$RT/Contents/Resources/default/idle.webp"
    printf bg >"$RT/Contents/Resources/theme/table-bg.webp"
    printf '{\n  "default/idle.webp": "%s",\n  "theme/table-bg.webp": "%s"\n}\n' "$(printf idle | shasum -a 256 | cut -d' ' -f1)" "$(printf bg | shasum -a 256 | cut -d' ' -f1)" >"$T/rt/art.json"
    ROUNDTABLE_ART=$T/rt/art.json
    echo '{}' >"$RT/Contents/Resources/theme/theme.json"
    echo licence >"$RT/Contents/Resources/LICENSE-PICTURES.md"
    echo icns >"$RT/Contents/Resources/icon.icns"
}
mkrt
check "roundtable/public build passes and says its version" eq "$(roundtable_app_check "$RT" 2>/dev/null)" 0.1.0
check "roundtable/a trailing slash is the same app" eq "$(roundtable_app_check "$RT/" 2>/dev/null)" 0.1.0
mkrt && printf other >"$RT/Contents/Resources/theme/table-bg.webp"
check "roundtable/a backdrop not the default one is refused" not roundtable_app_check "$RT" 2>/dev/null
mkrt && rm "$RT/Contents/Resources/theme/table-bg.webp"
check "roundtable/an older build without the default theme passes" eq "$(roundtable_app_check "$RT" 2>/dev/null)" 0.1.0
check "roundtable/and it is said" grep -q '少了 1 张' <(roundtable_app_check "$RT" 2>&1 >/dev/null || true)
mkrt && rm "$RT/Contents/Resources/LICENSE-PICTURES.md"
check "roundtable/pictures without their licence are refused" not roundtable_app_check "$RT" 2>/dev/null
rm "$RT/Contents/Resources/default/idle.webp" "$RT/Contents/Resources/theme/table-bg.webp"
check "roundtable/no picture needs no licence" eq "$(roundtable_app_check "$RT" 2>/dev/null)" 0.1.0
mkrt && echo png >"$RT/Contents/Resources/theme/table-bg.png"
check "roundtable/a picture not on the list is refused" not roundtable_app_check "$RT" 2>/dev/null
check "roundtable/the refusal says it is private" grep -q 私有素材 <(roundtable_app_check "$RT" 2>&1 >/dev/null || true)
mkrt && mkdir -p "$RT/Contents/Resources/characters/x" && echo png >"$RT/Contents/Resources/characters/x/idle.png"
check "roundtable/a Host's picture is refused" not roundtable_app_check "$RT" 2>/dev/null
mkrt && echo live >"$RT/Contents/Resources/model.p2lrt"
check "roundtable/a live model is refused" not roundtable_app_check "$RT" 2>/dev/null
mkrt && rm "$RT/Contents/Resources/rapp-public.json"
check "roundtable/no rapp-public.json is refused" not roundtable_app_check "$RT" 2>/dev/null
mkrt && echo '{"public": false}' >"$RT/Contents/Resources/rapp-public.json"
check "roundtable/public false is refused" not roundtable_app_check "$RT" 2>/dev/null
mkrt && plutil -replace CFBundleIdentifier -string com.x.other "$RT/Contents/Info.plist"
check "roundtable/another bundle id is refused" not roundtable_app_check "$RT" 2>/dev/null
mkrt && rm "$RT/Contents/MacOS/rapp-roundtable"
check "roundtable/no program is refused" not roundtable_app_check "$RT" 2>/dev/null
mkrt && mv "$RT" "$T/rt/other.app"
check "roundtable/another name is refused" not roundtable_app_check "$T/rt/other.app" 2>/dev/null
# package-macos.sh: checked before dist/ is wiped, in Helpers, arch-checked, signed before the app that holds it.
PM=scripts/package-macos.sh
line_of() { grep -nF -- "$1" "$PM" | head -1 | cut -d: -f1; }
check "roundtable/checked before the wipe" test "$(line_of 'roundtable_app_check "$RT_ARG"')" -lt "$(line_of 'rm -rf "$DIST" && mkdir -p "$DIST"')"
check "roundtable/put in Contents/Helpers" grep -qF 'ditto "$RT_STASH" "$APP/Contents/Helpers/rapp-roundtable.app"' "$PM"
check "roundtable/its program is arch-checked" grep -qF '"$APP/Contents/Frameworks/FlutterMacOS.framework/Versions/A/FlutterMacOS" ${RT_BIN:+"$RT_BIN"}; do' "$PM"
check "roundtable/signed before rapp.app" test "$(line_of '-i app.rapp.roundtable "$APP/Contents/Helpers/rapp-roundtable.app"')" -lt "$(line_of '"${SIGN[@]}" --entitlements gui/macos/Runner/Release.entitlements "$APP"')"

# The Windows scripts never read $LASTEXITCODE of a program cut short by Select-Object -First (win-host-version).
if ! WINPIPE_OUT=$(node --test scripts/windows-native-pipe.test.mjs 2>&1); then
    printf '%s\n' "$WINPIPE_OUT" | tail -40 >&2
    echo "FAIL: windows native pipes (node --test scripts/windows-native-pipe.test.mjs)" >&2
    exit 1
fi

# The Windows release tools (windows-manifest.mjs, publish-windows-release.sh with fake gh/curl, sync-windows-manifest.sh).
if ! WINREL_OUT=$(node --test scripts/windows-release.test.mjs 2>&1); then
    printf '%s\n' "$WINREL_OUT" | tail -40 >&2
    echo "FAIL: windows release tools (node --test scripts/windows-release.test.mjs)" >&2
    exit 1
fi

echo "ALL OK"
