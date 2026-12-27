#!/usr/bin/env bash
# Smoke-test the JetKVM package (rapp-edge design §3, acceptance) in Docker: an ARMv7 BusyBox/uClibc container, like the
# JetKVM's own system, run through QEMU (binfmt). It unpacks the package and runs its smoke.sh: the programs start,
# password set, connect, a terminal in tmux typed into and read back, and still there after the service restarts.
#   scripts/test-edge.sh dist/rapp-<version>-linux-armv7-edge.tar.gz
# Needs Docker (colima start) and, once per VM, QEMU for ARM: this script installs it with tonistiigi/binfmt.
# Under QEMU the memory figures smoke.sh prints include the emulator's own; only the JetKVM gives the real ones.
set -euo pipefail
tgz=${1:?usage: test-edge.sh <rapp-…-linux-armv7-edge.tar.gz>}
tgz=$(cd "$(dirname "$tgz")" && pwd -P)/$(basename "$tgz")
name=$(basename "$tgz" .tar.gz)
docker info >/dev/null 2>&1 || { echo 'Docker is not running: start it (colima start) and run again.' >&2; exit 1; }
if ! docker run --rm --platform linux/arm/v7 busybox:1.36.1-uclibc true >/dev/null 2>&1; then
    echo "== QEMU for ARM (binfmt)"
    docker run --privileged --rm tonistiigi/binfmt:qemu-v8.1.5 --install arm
fi
work=$(mktemp -d "$HOME/.rapp-edge-test.XXXXXX")
trap 'rm -rf "$work"' EXIT
tar -xzf "$tgz" -C "$work"
echo "== smoke.sh in busybox:1.36.1-uclibc (linux/arm/v7)"
docker run --rm --platform linux/arm/v7 -v "$work:/userdata" busybox:1.36.1-uclibc sh "/userdata/$name/smoke.sh"
echo "== install.sh, S95rapp start/stop in the same image"
docker run --rm --platform linux/arm/v7 -v "$work:/pkg:ro" busybox:1.36.1-uclibc sh -c '
    set -e
    mkdir -p /userdata
    sh /pkg/'"$name"'/install.sh
    i=0; until [ -s /userdata/rapp/data/local/ipc.token ] || [ $i -ge 60 ]; do sleep 1; i=$((i+1)); done
    /userdata/init.d/S95rapp status
    printf "smoke-password-2\n" | /userdata/rapp/rapp password set --stdin
    /userdata/rapp/rapp connect >/dev/null && echo "ok    connect after install"
    /userdata/init.d/S95rapp stop
    ! /userdata/init.d/S95rapp status >/dev/null && echo "ok    stopped"
    tail -5 /userdata/rapp/log/keep.log
'
