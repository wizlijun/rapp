#!/usr/bin/env bash
# Build dist/rapp-<version>-linux-armv7-edge.tar.gz and its -SHA256SUMS (rapp-edge design §3.2): rApp for the JetKVM,
# ARMv7 hard-float, statically linked against musl (the JetKVM has uClibc), with a static tmux.
#
# Cross-built on this Mac, no Docker: Rust's own musl target (its crt and libc) linked by rust-lld; the C parts (ring,
# tmux, libevent, ncurses) compiled by zig cc. What it needs is downloaded once into the cache and checked by sha256:
# zig (the PyPI wheel), Rust's armv7 musl std when rustup has no such target, and the tmux sources.
# The source is the committed HEAD (git archive), never the working tree; the cargo target dir is in the cache, not in
# any checkout's rust/target.
#
# Env: DIST_DIR (default dist/), JOBS (cargo -j, default 4), RAPP_EDGE_CACHE (default ~/Library/Caches/rapp-edge),
# RAPP_EDGE_VERSION=<x.y.z> (tests only: build that version number into a copy of the source).
# Test it with scripts/test-edge.sh <the tar.gz> (Docker).
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
export PATH="$HOME/.cargo/bin:$PATH"
[[ -z $(git status --porcelain) ]] || { echo 'Commit source changes before packaging.' >&2; exit 1; }
version=$(awk '/^\[workspace.package\]/{p=1} p&&/^version *=/{gsub(/[" ]/,"",$0); sub(/version=/,"",$0); print; exit}' rust/Cargo.toml)
bump=${RAPP_EDGE_VERSION:-}
if [[ -n $bump ]]; then
    [[ $bump =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "RAPP_EDGE_VERSION is x.y.z: $bump" >&2; exit 1; }
    version=$bump
fi
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Cannot read the version from rust/Cargo.toml" >&2; exit 1; }
target=armv7-unknown-linux-musleabihf
name="rapp-$version-linux-armv7-edge"
dist=${DIST_DIR:-$repo/dist}
mkdir -p "$dist"
dist=$(cd "$dist" && pwd -P)
for a in "$name.tar.gz" "$name-SHA256SUMS"; do
    [[ ! -e $dist/$a ]] || { echo "Already exists: $dist/$a" >&2; exit 1; }
done
cache=${RAPP_EDGE_CACHE:-$HOME/Library/Caches/rapp-edge}
mkdir -p "$cache/dl"
cache=$(cd "$cache" && pwd -P)

fetch() { # url sha256 file
    if [[ ! -f $3 ]] || ! echo "$2  $3" | shasum -a 256 -c - >/dev/null 2>&1; then
        curl -sSfL --retry 3 --max-time 600 -o "$3.part" "$1"
        mv "$3.part" "$3"
    fi
    echo "$2  $3" | shasum -a 256 -c - >/dev/null || { echo "sha256 does not match: $3" >&2; exit 1; }
}

# zig 0.13.0 (the C compiler for ARMv7 musl), from its PyPI wheel.
case "$(uname -s)-$(uname -m)" in
Darwin-arm64) wheel=7f/a9/7f3066db62ef80ab9adf79ddf4f0d3b3d4003099bdb0afe3fbbad7b2495d/ziglang-0.13.0.post1-py3-none-macosx_12_0_arm64.whl
    wsum=081143c208494c35fe9c683573ecccdacf9b3af6c3d9cf9452138b4ef8ef0901 ;;
Linux-aarch64) wheel=49/a3/7b0998dee834ef22c6c72c4e3c5c4d7dde06a990acf10ab2db5f59d1d31c/ziglang-0.13.0.post1-py3-none-manylinux_2_17_aarch64.manylinux2014_aarch64.musllinux_1_1_aarch64.whl
    wsum=b2ab883f27e915bc34266ff6627f565b5cc7b3c566b5a91f633b4174d52119a9 ;;
*) echo "No zig pinned for $(uname -s)-$(uname -m)" >&2; exit 1 ;;
esac
zigdir=$cache/zig-0.13.0.post1
if [[ ! -x $zigdir/ziglang/zig ]]; then
    fetch "https://files.pythonhosted.org/packages/$wheel" "$wsum" "$cache/dl/ziglang.whl"
    rm -rf "$zigdir" && mkdir -p "$zigdir"
    (cd "$zigdir" && unzip -q "$cache/dl/ziglang.whl" 'ziglang/*')
    chmod +x "$zigdir/ziglang/zig"
fi
zig=$zigdir/ziglang/zig
export ZIG_GLOBAL_CACHE_DIR=$cache/zig-cache ZIG_LOCAL_CACHE_DIR=$cache/zig-cache
mkdir -p "$cache/bin"
cat >"$cache/bin/armv7-cc" <<EOF
#!/bin/sh
# cc-rs adds clang's --target=…; zig takes its own -target.
for a; do
    shift
    case \$a in --target=*) continue ;; esac
    set -- "\$@" "\$a"
done
exec "$zig" cc -target arm-linux-musleabihf -mcpu=cortex_a7 "\$@"
EOF
printf '#!/bin/sh\nexec "%s" ar "$@"\n' "$zig" >"$cache/bin/armv7-ar"
chmod +x "$cache/bin/armv7-cc" "$cache/bin/armv7-ar"

# Rust's std for the target: rustup's when it has it, else the release's own tarball (checked against its .sha256).
rust=$(rustc --version | awk '{print $2}')
host=$(rustc -vV | awk '/^host:/ {print $2}')
rustflags="-C linker-flavor=ld.lld"
if ! rustup target list --installed 2>/dev/null | grep -qx "$target" && ! rustup target add "$target" >/dev/null 2>&1; then
    std=$cache/rust-std-$rust
    if [[ ! -d $std/lib/rustlib/$target/lib ]]; then
        f=rust-std-$rust-$target.tar.xz
        sum=$(curl -sSfL --retry 3 "https://static.rust-lang.org/dist/$f.sha256" | awk '{print $1}')
        fetch "https://static.rust-lang.org/dist/$f" "$sum" "$cache/dl/$f"
        rm -rf "$std" "$cache/rust-std-x" && mkdir -p "$cache/rust-std-x"
        tar -xJf "$cache/dl/$f" -C "$cache/rust-std-x"
        mv "$cache/rust-std-x/rust-std-$rust-$target/rust-std-$target" "$std"
        rm -rf "$cache/rust-std-x"
    fi
    rustflags="--sysroot $std $rustflags"
fi
lld=$(rustc --print sysroot)/lib/rustlib/$host/bin/rust-lld
[[ -x $lld ]] || { echo "rust-lld is missing: $lld" >&2; exit 1; }

# The static tmux, built again only when its script changed.
tsum=$(shasum -a 256 scripts/edge/build-tmux.sh | cut -c1-16)
if [[ ! -x $cache/tmux-$tsum/tmux ]]; then
    echo "== tmux"
    JOBS=${JOBS:-4} scripts/edge/build-tmux.sh "$zig" "$cache/tmux-$tsum" "$cache/dl" >/dev/null
fi

work=$(mktemp -d "$dist/.edge.XXXXXX")
trap 'rm -rf "$work"' EXIT
# What the Rust crates include_str! from outside rust/ comes along.
git archive --format=tar HEAD rust services scripts/edge LICENSE integrations gui/assets gui/lib docs/superpowers | tar -xf - -C "$work"
commit=$(git rev-parse HEAD)
if [[ -n $bump ]]; then
    sed -i.orig "/^\[workspace.package\]/,/^\[/ s/^version = \".*\"/version = \"$bump\"/" "$work/rust/Cargo.toml"
    rm -f "$work/rust/Cargo.toml.orig"
    locked=
else
    locked=--locked
fi
echo "== cargo build (version $version, $target, -j ${JOBS:-4})"
(cd "$work/rust" && env \
    CARGO_TARGET_DIR="$cache/target" \
    CC_armv7_unknown_linux_musleabihf="$cache/bin/armv7-cc" AR_armv7_unknown_linux_musleabihf="$cache/bin/armv7-ar" \
    CARGO_TARGET_ARMV7_UNKNOWN_LINUX_MUSLEABIHF_LINKER="$lld" \
    CARGO_TARGET_ARMV7_UNKNOWN_LINUX_MUSLEABIHF_RUSTFLAGS="$rustflags" \
    cargo build -j "${JOBS:-4}" $locked --profile edge --target $target -p rapp-service -p rapp-term -p rapp-cli \
    --no-default-features --features rapp-service/edge,rapp-cli/edge)
stage=$work/stage/$name
mkdir -p "$stage/licenses"
for p in rapp-service rapp-term rapp-cli; do cp "$cache/target/$target/edge/$p" "$stage/"; done
cp "$cache/tmux-$tsum/tmux" "$stage/"
cp "$cache/tmux-$tsum/licenses/"* "$stage/licenses/"
for p in rapp rapp-keep S95rapp install.sh uninstall.sh smoke.sh README.txt; do cp "$work/scripts/edge/$p" "$stage/"; done
cp "$work/LICENSE" "$stage/"
# The terminal descriptions tmux and an ssh client need, where ncurses in this tmux looks first (build-tmux.sh).
for t in xterm-256color xterm screen-256color screen tmux-256color tmux vt100 linux; do
    for d in /usr/share/terminfo /lib/terminfo /usr/lib/terminfo; do
        f=$(ls "$d"/*/"$t" 2>/dev/null | head -1)
        if [[ -n $f ]]; then
            mkdir -p "$stage/share/terminfo/${t:0:1}"
            cp "$f" "$stage/share/terminfo/${t:0:1}/$t"
            break
        fi
    done
done
chmod 0755 "$stage"/rapp-service "$stage"/rapp-term "$stage"/rapp-cli "$stage"/tmux "$stage"/rapp "$stage"/rapp-keep \
    "$stage"/S95rapp "$stage"/install.sh "$stage"/uninstall.sh "$stage"/smoke.sh
# Every program must be ARMv7 (EABI5) and static: the JetKVM has uClibc, not musl or glibc.
for p in rapp-service rapp-term rapp-cli tmux; do
    file -b "$stage/$p" | grep -q 'ARM, EABI5.*statically linked' || { echo "not a static ARMv7 program: $p: $(file -b "$stage/$p")" >&2; exit 1; }
done
printf '{\n  "version": "%s",\n  "source_commit": "%s",\n  "source_url": "https://github.com/wizlijun/rapp/tree/%s",\n  "platform": "linux-armv7-edge",\n  "target": "%s",\n  "rust": "%s",\n  "zig": "0.13.0",\n  "tmux": "%s",\n  "built_on": "%s"\n}\n' \
    "$version" "$commit" "$commit" "$target" "$(rustc --version)" "3.5a" "$(uname -sm)" >"$stage/BUILD-INFO.json"
# Plain ustar/pax entries only: no macOS metadata or extended attributes for BusyBox tar to trip over.
if [[ $(uname -s) == Darwin ]]; then
    (cd "$work/stage" && COPYFILE_DISABLE=1 tar -czf "$work/$name.tar.gz" --no-mac-metadata --no-xattrs --no-acls --uid 0 --gid 0 --uname root --gname root "$name")
else
    (cd "$work/stage" && tar -czf "$work/$name.tar.gz" --owner=0 --group=0 --no-xattrs --no-acls "$name")
fi
mv "$work/$name.tar.gz" "$dist/$name.tar.gz"
(cd "$dist" && shasum -a 256 "$name.tar.gz" >"$name-SHA256SUMS")
echo "== done"
for p in rapp-service rapp-term rapp-cli tmux; do echo "$p: $(stat -f %z "$stage/$p" 2>/dev/null || stat -c %s "$stage/$p") bytes"; done
echo "$dist/$name.tar.gz"
echo "sha256: $(cut -d' ' -f1 "$dist/$name-SHA256SUMS")"
echo "size: $(stat -f %z "$dist/$name.tar.gz" 2>/dev/null || stat -c %s "$dist/$name.tar.gz")"
