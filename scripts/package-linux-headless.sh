#!/usr/bin/env bash
# Build dist/rapp-<version>-linux-arm64-headless.tar.gz and its -SHA256SUMS (headless design §6) on this Mac, in Docker
# (linux/arm64 ubuntu:20.04, native on Apple silicon: the glibc 2.31 baseline runs on 20.04 and 22.04).
# The source is the committed HEAD (git archive), never the working tree; the cargo registry and target dir live in
# Docker volumes (rapp-headless-cargo, rapp-headless-target), not in any checkout's rust/target.
#
# Env: DIST_DIR (default dist/, must be under $HOME for colima to see it), JOBS (cargo -j, default 4),
# RAPP_HEADLESS_VERSION=<x.y.z> (tests only: build that version number into a copy of the source).
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
export PATH="$HOME/.cargo/bin:$PATH"
[[ -z $(git status --porcelain) ]] || { echo 'Commit source changes before packaging.' >&2; exit 1; }
version=$(awk '/^\[workspace.package\]/{p=1} p&&/^version *=/{gsub(/[" ]/,"",$0); sub(/version=/,"",$0); print; exit}' rust/Cargo.toml)
bump=${RAPP_HEADLESS_VERSION:-}
if [[ -n $bump ]]; then
    [[ $bump =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "RAPP_HEADLESS_VERSION is x.y.z: $bump" >&2; exit 1; }
    version=$bump
fi
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Cannot read the version from rust/Cargo.toml" >&2; exit 1; }
name="rapp-$version-linux-arm64-headless"
dist=${DIST_DIR:-$repo/dist}
mkdir -p "$dist"
dist=$(cd "$dist" && pwd -P)
for a in "$name.tar.gz" "$name-SHA256SUMS"; do
    [[ ! -e $dist/$a ]] || { echo "Already exists: $dist/$a" >&2; exit 1; }
done
docker info >/dev/null 2>&1 || { echo 'Docker is not running: start it (colima start) and run again.' >&2; exit 1; }
rust=${RAPP_RUST_VERSION:-$( (rustc --version 2>/dev/null || true) | awk '{print $2}')}
rust=${rust:-1.99.1}
image="rapp-headless-build:20.04-$rust"
if ! docker image inspect "$image" >/dev/null 2>&1; then
    echo "== build image $image"
    nice -n 19 docker build --platform linux/arm64 --build-arg "RUST_VERSION=$rust" -t "$image" scripts/linux-headless
fi
work=$(mktemp -d "$dist/.headless.XXXXXX")
trap 'rm -rf "$work"' EXIT
# What the Rust crates include_str! from outside rust/ comes along (gui/assets, integrations/host, docs/superpowers…).
git archive --format=tar -o "$work/src.tar" HEAD rust services scripts/linux-headless LICENSE integrations gui/assets gui/lib docs/superpowers
commit=$(git rev-parse HEAD)
echo "== cargo build in $image (version $version, -j ${JOBS:-4})"
docker run --rm --platform linux/arm64 \
    -v rapp-headless-cargo:/opt/cargo/registry -v rapp-headless-target:/target -v "$work:/work" \
    -e CARGO_TARGET_DIR=/target -e "NAME=$name" -e "VERSION=$version" -e "BUMP=$bump" -e "COMMIT=$commit" \
    -e "JOBS=${JOBS:-4}" "$image" bash -euo pipefail -c '
        mkdir -p /src && tar -xf /work/src.tar -C /src
        cd /src/rust
        locked=--locked
        if [ -n "$BUMP" ]; then
            sed -i "/^\[workspace.package\]/,/^\[/ s/^version = \".*\"/version = \"$BUMP\"/" Cargo.toml
            locked=
        fi
        nice -n 19 cargo build --release -j "$JOBS" $locked -p rapp-service -p rapp-term -p rapp-cli -p rapp-center --features rapp-service/headless
        stage=/work/stage/$NAME
        mkdir -p "$stage"
        for p in rapp-service rapp-term rapp-cli rapp-center; do cp "/target/release/$p" "$stage/"; strip "$stage/$p"; done
        for p in rapp install.sh uninstall.sh rollback.sh rapp.service rapp-rollback.service README.txt; do
            cp "/src/scripts/linux-headless/$p" "$stage/"
        done
        cp /src/LICENSE "$stage/"
        chmod 0755 "$stage"/rapp "$stage"/install.sh "$stage"/uninstall.sh "$stage"/rollback.sh
        glibc=$(ldd --version | sed -n 1p | awk "{print \$NF}")
        os=$(. /etc/os-release && echo "$PRETTY_NAME")
        printf "{\n  \"version\": \"%s\",\n  \"source_commit\": \"%s\",\n  \"source_url\": \"https://github.com/wizlijun/rapp/tree/%s\",\n  \"platform\": \"linux-arm64-headless\",\n  \"rust\": \"%s\",\n  \"built_on\": \"%s\",\n  \"glibc\": \"%s\"\n}\n" \
            "$VERSION" "$COMMIT" "$COMMIT" "$(rustc --version)" "$os" "$glibc" > "$stage/BUILD-INFO.json"
        "$stage/rapp-service" --version | grep -x "rapp-service $VERSION" >/dev/null
        # No graphics library may be linked (design, anti-goals).
        if readelf -d "$stage"/rapp-service "$stage"/rapp-term "$stage"/rapp-cli "$stage"/rapp-center | grep NEEDED | grep -Ei "gtk|gdk|wayland|x11|xcb|webkit|egl|gl[.]so"; then
            echo "a graphics library is linked" >&2; exit 1
        fi
        cd /work/stage && tar -czf "/work/$NAME.tar.gz" --owner=0 --group=0 "$NAME"
    '
mv "$work/$name.tar.gz" "$dist/$name.tar.gz"
(cd "$dist" && shasum -a 256 "$name.tar.gz" > "$name-SHA256SUMS")
echo "== done"
echo "$dist/$name.tar.gz"
echo "sha256: $(cut -d' ' -f1 "$dist/$name-SHA256SUMS")"
echo "size: $(stat -f %z "$dist/$name.tar.gz")"
