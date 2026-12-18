#!/usr/bin/env bash
# Smoke test of the headless Linux ARM64 package (headless design §6) in linux/arm64 ubuntu:20.04 and ubuntu:22.04
# containers: no graphics library, install, the service up without a screen, password and connect string, relay
# settings, a terminal in tmux that echoes and outlives a service restart (scripts/linux-headless/smoke.sh).
#   scripts/test-linux-headless.sh [<rapp-…-linux-arm64-headless.tar.gz>]   (default: the current version in dist/)
# The package must be under $HOME (colima shares only that). Part of the release gate.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(awk '/^\[workspace.package\]/{p=1} p&&/^version *=/{gsub(/[" ]/,"",$0); sub(/version=/,"",$0); print; exit}' rust/Cargo.toml)
tgz=${1:-dist/rapp-$version-linux-arm64-headless.tar.gz}
[[ -f $tgz ]] || { echo "No package: $tgz (scripts/package-linux-headless.sh makes it)" >&2; exit 1; }
tgz=$(cd "$(dirname "$tgz")" && pwd -P)/$(basename "$tgz")
docker info >/dev/null 2>&1 || { echo 'Docker is not running: start it (colima start) and run again.' >&2; exit 1; }
work=$(mktemp -d "$(dirname "$tgz")/.smoke.XXXXXX")
trap 'rm -rf "$work"' EXIT
cp "$tgz" scripts/linux-headless/smoke.sh "$work/"
for img in ${RAPP_SMOKE_IMAGES:-ubuntu:20.04 ubuntu:22.04}; do
    echo "######## $img"
    docker run --rm --platform linux/arm64 -v "$work:/pkg:ro" -e "PKG=$(basename "$tgz")" "$img" bash /pkg/smoke.sh
done
echo "######## all passed"
