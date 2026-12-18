#!/usr/bin/env bash
# Online upgrade and automatic rollback of the headless package (headless design §5) in a linux/arm64 Ubuntu container
# that boots systemd (privileged): N → N+1 with a terminal open, then a broken N+2 that systemd puts back.
#   scripts/test-linux-headless-update.sh <N 的包> <N+1 的包>
# Both packages under $HOME (colima shares only that); N+1 from RAPP_HEADLESS_VERSION=… scripts/package-linux-headless.sh.
# Env: RAPP_UPDATE_BASES (default "ubuntu:22.04 ubuntu:20.04").
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $# -eq 2 && -f $1 && -f $2 ]] || { echo "usage: $0 <old.tar.gz> <new.tar.gz>" >&2; exit 2; }
ver() { basename "$1" | sed -E 's/^rapp-([0-9.]+)-linux-arm64-headless\.tar\.gz$/\1/'; }
old=$(ver "$1"); new=$(ver "$2")
bad=$(echo "$new" | awk -F. '{print $1"."$2"."$3+1}')
work=$(mktemp -d "$(cd "$(dirname "$1")" && pwd -P)/.update.XXXXXX")
name=rapp-update-test-$$
trap 'docker rm -f "$name" >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
cp "$1" "$2" scripts/linux-headless/update-test.sh "$work/"
for base in ${RAPP_UPDATE_BASES:-ubuntu:22.04 ubuntu:20.04}; do
    tag="rapp-headless-systemd:${base#ubuntu:}"
    docker image inspect "$tag" >/dev/null 2>&1 ||
        nice -n 19 docker build --platform linux/arm64 --build-arg "BASE=$base" -t "$tag" -f scripts/linux-headless/Dockerfile.systemd scripts/linux-headless
    echo "######## ${base}（systemd）"
    docker rm -f "$name" >/dev/null 2>&1 || true
    docker run -d --name "$name" --platform linux/arm64 --privileged --cgroupns=host \
        -v /sys/fs/cgroup:/sys/fs/cgroup:rw --tmpfs /run --tmpfs /run/lock -v "$work:/pkg:ro" "$tag" >/dev/null
    for _ in $(seq 1 60); do
        state=$(docker exec "$name" systemctl is-system-running 2>/dev/null || true)
        [[ $state == running || $state == degraded ]] && break
        sleep 1
    done
    echo "systemd: $state"
    docker exec -e "OLD=$old" -e "NEW=$new" -e "BAD=$bad" "$name" bash /pkg/update-test.sh
    docker rm -f "$name" >/dev/null
done
echo "######## all passed"
