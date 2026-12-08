# Pure helpers for package-macos.sh signing; source it, nothing runs here.
# Tested by scripts/test-package.sh with recorded security/codesign output.

# Sub-programs and the code-signing identifiers they must end up with.
EXPECTED_IDS="rapp-service:com.rapp.service rapp-hub:com.rapp.hub rapp-term:com.rapp.term rapp-center:com.rapp.center rapp-cli:com.rapp.cli rapp-host:com.rapp.host rapp-client:com.rapp.client rapp-daemon:com.rapp.daemon"

# pick_identity <find-identity text> [set|unset] [RAPP_SIGN_APP value]
# Prints "<kind> <sha>", kind = devid|dev|custom|adhoc (sha is "-" for adhoc).
# Order: explicit RAPP_SIGN_APP (empty = ad-hoc) > Developer ID Application >
# Apple Development > ad-hoc. Apple Distribution is never picked.
pick_identity() {
    local ids=$1 flag=${2-unset} val=${3-} sha
    pick_by_name() { printf '%s\n' "$ids" | sed -n "s/^ *[0-9]*) \([0-9A-F]\{40\}\) \"$1:.*/\1/p" | head -1; }
    if [ "$flag" = set ]; then
        if [ -z "$val" ]; then
            echo "adhoc -"
        elif printf '%s\n' "$ids" | grep -F "$val" | grep -q 'Developer ID Application'; then
            echo "devid $val"
        else
            echo "custom $val"
        fi
        return 0
    fi
    sha=$(pick_by_name "Developer ID Application")
    if [ -n "$sha" ]; then echo "devid $sha"; return 0; fi
    sha=$(pick_by_name "Apple Development")
    if [ -n "$sha" ]; then echo "dev $sha"; return 0; fi
    echo "adhoc -"
}

# apple_events_entitlements <program> <repo root>: the entitlements file that lets <program> send Apple Events under
# the hardened runtime, or nothing. rapp-term sends them and rapp-service starts it. The app's main program needs it as
# well (gui/macos/Runner/Release.entitlements): the prompt is in the app's name, and without the entitlement there macOS
# refuses at once, and no prompt ever shows.
apple_events_entitlements() {
    case $1 in
    rapp-service | rapp-term) echo "$2/scripts/apple-events.entitlements" ;;
    esac
}

# grants_apple_events <codesign -d --entitlements - --xml output>: true when the signed program may send Apple Events.
grants_apple_events() {
    [ "$(printf '%s' "${1-}" | plutil -extract 'com\.apple\.security\.automation\.apple-events' raw -o - - 2>/dev/null)" = true ]
}

# runtime_flags <kind>: hardened runtime + timestamp only for Developer ID.
runtime_flags() { [ "${1-}" = devid ] && echo "--options runtime --timestamp" || true; }

# is_cdhash_dr <codesign -d -r- output>: true when the designated requirement is
# a bare cdhash (ad-hoc), which changes on every build.
is_cdhash_dr() { printf '%s\n' "$1" | grep -q 'designated => cdhash H"'; }

# identifier_of <codesign -d -v output>: value of the Identifier= line.
identifier_of() { printf '%s\n' "$1" | sed -n 's/^Identifier=//p' | head -1; }
