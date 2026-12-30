#!/bin/bash
# Ships a built Windows package (the publish job of .github/workflows/windows-release.yml):
#   1. latest.json in <dist> is for <version> and matches the zip (scripts/windows-manifest.mjs check);
#   2. the GitHub release v<version> exists and is published (the macOS release session makes it);
#   3. uploads rapp-<v>-windows-x64-setup.exe, rapp-<v>-windows-x64.zip and rapp-<v>-windows-x64-SHA256SUMS into it;
#   4. downloads each one back without a token and compares sha256 with what was built;
#   5. reads the update-windows manifest: only if <version> is newer or the same (decide), uploads latest.json there
#      and downloads it back to compare; an older <version> (a backfill) leaves it alone;
#   6. checks Latest is still a vX.Y.Z release, not update-windows.
# Any step that fails stops here with exit 1: later steps are not done, so a package that did not check out never
# reaches the manifest installed machines read.
#
# Usage: scripts/publish-windows-release.sh <dist dir> <version>
# <dist dir> holds the three files above, latest.json and BUILD-INFO.json (what the build job uploads).
# Env: REPO (default wizlijun/rapp), GH (gh), CURL (curl), NODE (node), DOWNLOAD_BASE
# (https://github.com/$REPO/releases/download), FETCH_TRIES (5), FETCH_SLEEP (10 s), GITHUB_STEP_SUMMARY (optional).
set -euo pipefail

DIST=${1:?usage: publish-windows-release.sh <dist dir> <version>}
V=${2:?usage: publish-windows-release.sh <dist dir> <version>}
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=${REPO:-wizlijun/rapp}
GH=${GH:-gh}
CURL=${CURL:-curl}
NODE=${NODE:-node}
DOWNLOAD_BASE=${DOWNLOAD_BASE:-https://github.com/$REPO/releases/download}
FETCH_TRIES=${FETCH_TRIES:-5}
FETCH_SLEEP=${FETCH_SLEEP:-10}
TAG=v$V
MANIFEST_TAG=update-windows

say() { echo "publish-windows: $*"; }
fail() {
    echo "::error::publish-windows: $*" >&2
    summary "**Windows $V not published**: $*"
    exit 1
}
summary() { if [ -n "${GITHUB_STEP_SUMMARY-}" ]; then echo "$*" >>"$GITHUB_STEP_SUMMARY"; fi; }
sha_of() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }

case "$V" in
*[!0-9.]* | .* | *. | *..* | '') fail "not a version: $V" ;;
esac
[ "$(printf '%s' "$V" | tr -cd . | wc -c | tr -d ' ')" = 2 ] || fail "not a version: $V"

SETUP=rapp-$V-windows-x64-setup.exe
ZIP=rapp-$V-windows-x64.zip
SUMS=rapp-$V-windows-x64-SHA256SUMS
ASSETS=("$SETUP" "$ZIP" "$SUMS")
for f in "${ASSETS[@]}" latest.json; do
    [ -s "$DIST/$f" ] || fail "$DIST/$f is missing or empty"
done

# 1. The manifest is this version's and matches the zip.
"$NODE" "$HERE/windows-manifest.mjs" check "$DIST/latest.json" --version "$V" --zip "$DIST/$ZIP" ||
    fail "latest.json does not match $ZIP"

# 2. The release is there and published.
draft=$("$GH" release view "$TAG" --repo "$REPO" --json isDraft --jq .isDraft 2>&1) ||
    fail "no GitHub release $TAG ($draft); the macOS release session makes it. Run the workflow again once it is there"
[ "$draft" = false ] || fail "$TAG is still a draft ($draft); run the workflow again once it is published"

# GET <url> into <file>, a few times; prints the last HTTP status (000 when there was no answer).
fetch() {
    local url=$1 out=$2 code=000 i
    for ((i = 1; i <= FETCH_TRIES; i++)); do
        code=$("$CURL" -sSL --max-time 300 -o "$out" -w '%{http_code}' "$url" 2>/dev/null) || code=000
        case "$code" in 200 | 404) break ;; esac
        if [ "$i" -lt "$FETCH_TRIES" ]; then sleep "$FETCH_SLEEP"; fi
    done
    printf '%s' "$code"
}

# <tag> <name> <local file>: what anyone downloads is what was built.
served_matches() {
    local tag=$1 name=$2 local_file=$3 got want code i
    want=$(sha_of "$local_file")
    for ((i = 1; i <= FETCH_TRIES; i++)); do
        code=$(fetch "$DOWNLOAD_BASE/$tag/$name" "$WORK/served")
        if [ "$code" = 200 ]; then
            got=$(sha_of "$WORK/served")
            [ "$got" = "$want" ] && return 0
        fi
        if [ "$i" -lt "$FETCH_TRIES" ]; then sleep "$FETCH_SLEEP"; fi
    done
    echo "::error::publish-windows: $tag/$name served as HTTP $code sha256 ${got:-none}, built $want" >&2
    return 1
}

WORK=$(mktemp -d "${TMPDIR:-/tmp}/publish-windows.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

# 3. Upload into the version's release.
say "uploading ${ASSETS[*]} into $TAG"
(cd "$DIST" && "$GH" release upload "$TAG" "${ASSETS[@]}" --repo "$REPO" --clobber) || fail "upload into $TAG failed"

# 4. What GitHub serves is what was built.
for f in "${ASSETS[@]}"; do
    served_matches "$TAG" "$f" "$DIST/$f" || fail "$TAG/$f on GitHub is not the file that was built"
    say "$TAG/$f ok"
done
summary "Windows $V: setup.exe, zip and SHA256SUMS are in [$TAG](https://github.com/$REPO/releases/tag/$TAG)."

# 5. Point update-windows at it, never back.
code=$(fetch "$DOWNLOAD_BASE/$MANIFEST_TAG/latest.json" "$WORK/current.json")
case "$code" in
200) current=$WORK/current.json ;;
404) current='' && rm -f "$WORK/current.json" ;;
*) fail "could not read the $MANIFEST_TAG manifest (HTTP $code); it was not changed" ;;
esac
action=$("$NODE" "$HERE/windows-manifest.mjs" decide "$DIST/latest.json" ${current:+"$current"}) || fail "decide failed"
if [ "$action" = keep ]; then
    say "$MANIFEST_TAG manifest kept: it already offers a newer version than $V"
    summary "$MANIFEST_TAG manifest left as it was: it already offers a newer version than $V."
else
    if ! "$GH" release view "$MANIFEST_TAG" --repo "$REPO" --json tagName --jq .tagName >/dev/null 2>&1; then
        say "creating the $MANIFEST_TAG release"
        "$GH" release create "$MANIFEST_TAG" --repo "$REPO" --title "Windows update manifest" \
            --notes "Holds latest.json for installed Windows machines. Not a version." --latest=false \
            ${GITHUB_SHA:+--target "$GITHUB_SHA"} || fail "could not create the $MANIFEST_TAG release"
    fi
    (cd "$DIST" && "$GH" release upload "$MANIFEST_TAG" latest.json --repo "$REPO" --clobber) ||
        fail "upload of latest.json into $MANIFEST_TAG failed"
    served_matches "$MANIFEST_TAG" latest.json "$DIST/latest.json" ||
        fail "$MANIFEST_TAG/latest.json on GitHub is not the one that was built"
    say "$MANIFEST_TAG manifest now offers $V"
    summary "$MANIFEST_TAG manifest now offers $V: installed Windows machines pick it up on their next check."
fi

# 6. Latest stays a version release (it carries the macOS latest.json).
latest=$("$GH" api "repos/$REPO/releases/latest" --jq .tag_name 2>&1) || fail "could not read Latest ($latest)"
case "$latest" in
v[0-9]*) say "Latest is $latest" ;;
*) fail "Latest is $latest, not a version release: set a vX.Y.Z release back to Latest" ;;
esac
say "done $V"
