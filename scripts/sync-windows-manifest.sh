#!/bin/bash
# Puts the Windows update manifest on the website: fetches latest.json from GitHub's update-windows release into
# <website dir>/update/windows/latest.json, which website/build.mjs passes through unchanged. Run it right before the
# site is built and deployed (the macOS release session, CLAUDE.md step 5).
#
# Never writes a broken one or an older one (scripts/windows-manifest.mjs site): then the copy that was there stays.
# Installed Windows machines ask the website first and go on to GitHub when it is not newer than what they run
# (rust/update fetch_manifest_any), so a copy one version behind costs one request, not an update.
#
# Usage: scripts/sync-windows-manifest.sh [<website dir>]   (default: website/ beside this script)
# Prints "wrote", "same" or "kept"; exit 0. Could not fetch, or fetched a broken one: exit 3, nothing changed.
# Env: RAPP_WINDOWS_MANIFEST_URL (default the update-windows release asset; any URL curl reads, file:// for tests).
set -uo pipefail
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SITE=${1:-$HERE/../website}
URL=${RAPP_WINDOWS_MANIFEST_URL:-https://github.com/wizlijun/rapp/releases/download/update-windows/latest.json}
DEST=$SITE/update/windows/latest.json

if [ ! -d "$SITE" ]; then
    echo "sync-windows-manifest: no website directory at $SITE" >&2
    exit 3
fi
tmp=$(mktemp "${TMPDIR:-/tmp}/rapp-win-manifest.XXXXXX") || exit 3
trap 'rm -f "$tmp"' EXIT
if ! curl -fsSL --retry 2 --max-time 30 -o "$tmp" "$URL"; then
    echo "sync-windows-manifest: could not fetch $URL; $DEST left as it was" >&2
    exit 3
fi
node "$HERE/windows-manifest.mjs" site "$tmp" "$DEST"
