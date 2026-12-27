#!/usr/bin/env bash
# A static tmux for the JetKVM build (rapp-edge design §3.3): ncurses + libevent + tmux, cross-compiled for ARMv7
# hard-float musl with `zig cc`, so it runs on the JetKVM's uClibc system without any of its libraries.
#   build-tmux.sh <zig> <out-dir> [<download-dir>]
# The sources are downloaded once into <download-dir> (default <out-dir>/src) and checked against the sha256 below.
# ncurses looks for terminal descriptions in /userdata/rapp/share/terminfo first (the package brings the few that tmux and
# an ssh client need, see package-edge.sh), then where the system keeps them.
set -euo pipefail
zig=$(cd "$(dirname "$1")" && pwd -P)/$(basename "$1")
out=$2
mkdir -p "$out"
out=$(cd "$out" && pwd -P)
src=${3:-$out/src}
mkdir -p "$src"
src=$(cd "$src" && pwd -P)
jobs=${JOBS:-4}

fetch() { # url sha256
    local f
    f=$src/$(basename "$1")
    if [ ! -f "$f" ] || ! echo "$2  $f" | shasum -a 256 -c - >/dev/null 2>&1; then
        curl -sSfL --retry 3 --max-time 300 -o "$f.part" "$1"
        mv "$f.part" "$f"
    fi
    echo "$2  $f" | shasum -a 256 -c - >/dev/null || { echo "sha256 does not match: $f" >&2; exit 1; }
}
fetch https://invisible-island.net/archives/ncurses/ncurses-6.5.tar.gz 136d91bc269a9a5785e5f9e980bc76ab57428f604ce3e5a5a90cebc767971cc6
fetch https://github.com/libevent/libevent/releases/download/release-2.1.12-stable/libevent-2.1.12-stable.tar.gz 92e6de1be9ec176428fd2367677e61ceffc2ee1cb119035037a27d346b0403bb
fetch https://github.com/tmux/tmux/releases/download/3.5a/tmux-3.5a.tar.gz 16216bd0877170dfcc64157085ba9013610b12b082548c7c9542cc0103198951

work=$out/work
rm -rf "$work"
mkdir -p "$work/bin" "$work/prefix"
prefix=$work/prefix
# zig wants its own caches somewhere writable.
export ZIG_GLOBAL_CACHE_DIR=$work/zig-cache ZIG_LOCAL_CACHE_DIR=$work/zig-cache
target=arm-linux-musleabihf
for t in cc ar ranlib; do
    case $t in
    cc) printf '#!/bin/sh\nexec "%s" cc -target %s -mcpu=cortex_a7 "$@"\n' "$zig" "$target" ;;
    *) printf '#!/bin/sh\nexec "%s" %s "$@"\n' "$zig" "$t" ;;
    esac >"$work/bin/$target-$t"
    chmod +x "$work/bin/$target-$t"
done
export CC=$work/bin/$target-cc AR=$work/bin/$target-ar RANLIB=$work/bin/$target-ranlib
build=$(uname -m | sed s/arm64/aarch64/)-unknown-$(uname -s | tr A-Z a-z)
cflags="-Os -ffunction-sections -fdata-sections"

echo "== ncurses"
tar -xzf "$src/ncurses-6.5.tar.gz" -C "$work"
(cd "$work/ncurses-6.5" && CFLAGS="$cflags" ./configure --host=$target --build="$build" --prefix="$prefix" \
    --with-build-cc="${BUILD_CC:-cc}" --without-shared --with-normal --without-debug --without-cxx --without-cxx-binding \
    --without-ada --without-progs --without-tests --without-manpages --disable-db-install --enable-widec \
    --disable-home-terminfo --with-default-terminfo-dir=/userdata/rapp/share/terminfo \
    --with-terminfo-dirs=/userdata/rapp/share/terminfo:/usr/share/terminfo:/etc/terminfo:/lib/terminfo >"$work/ncurses.log" 2>&1 \
    && make -j"$jobs" libs >>"$work/ncurses.log" 2>&1 && make install.libs install.includes >>"$work/ncurses.log" 2>&1) \
    || { tail -40 "$work/ncurses.log" >&2; exit 1; }

echo "== libevent"
tar -xzf "$src/libevent-2.1.12-stable.tar.gz" -C "$work"
(cd "$work/libevent-2.1.12-stable" && CFLAGS="$cflags" ./configure --host=$target --build="$build" --prefix="$prefix" \
    --disable-shared --enable-static --disable-openssl --disable-mbedtls --disable-samples --disable-libevent-regress \
    --disable-debug-mode >"$work/libevent.log" 2>&1 && make -j"$jobs" >>"$work/libevent.log" 2>&1 \
    && make install >>"$work/libevent.log" 2>&1) || { tail -40 "$work/libevent.log" >&2; exit 1; }

echo "== tmux"
tar -xzf "$src/tmux-3.5a.tar.gz" -C "$work"
(cd "$work/tmux-3.5a" && CFLAGS="$cflags -I$prefix/include -I$prefix/include/ncursesw" LDFLAGS="-L$prefix/lib -Wl,--gc-sections" \
    PKG_CONFIG=false LIBEVENT_CFLAGS="-I$prefix/include" LIBEVENT_LIBS="-L$prefix/lib -levent_core" \
    LIBNCURSES_CFLAGS="-I$prefix/include/ncursesw" LIBNCURSES_LIBS="-L$prefix/lib -lncursesw" \
    ./configure --host=$target --build="$build" --prefix=/ --enable-static --disable-utf8proc >"$work/tmux.log" 2>&1 \
    && make -j"$jobs" >>"$work/tmux.log" 2>&1) || { tail -40 "$work/tmux.log" >&2; exit 1; }
cp "$work/tmux-3.5a/tmux" "$out/tmux"
mkdir -p "$out/licenses"
cp "$work/tmux-3.5a/COPYING" "$out/licenses/tmux-COPYING"
cp "$work/libevent-2.1.12-stable/LICENSE" "$out/licenses/libevent-LICENSE"
cp "$work/ncurses-6.5/COPYING" "$out/licenses/ncurses-COPYING"
"$zig" objcopy --strip-all "$out/tmux" "$out/tmux.stripped" 2>/dev/null && mv "$out/tmux.stripped" "$out/tmux" || true
rm -rf "$work"
echo "$out/tmux"
