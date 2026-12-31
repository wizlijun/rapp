#!/usr/bin/env bash
# The Rust tests of the headless Linux package's code (linux-tests), in a linux/arm64 container on this Mac (colima):
#   1. clippy -D warnings of rapp-service (headless), rapp-term, rapp-cli, rapp-testkit, all targets
#   2. cargo test -p rapp-service --features headless --lib
#   3. cargo test -p rapp-term --lib, and serve.rs's real-tmux launcher test
#   4. cargo test -p rapp-testkit of the Host / term commands / gates files (real rapp-term, service and CLI, in ptys)
# Every step runs even when one before failed; the last line is `######## all passed` or `######## FAILED: <steps>`.
#
#   scripts/test-linux-rust.sh [--require]
#
# Without Docker it says SKIPPED and exits 0; with --require (the release gate) it exits 1 then.
# The source is the committed HEAD plus uncommitted changes to tracked files (git stash create), never untracked files.
# Env: JOBS (cargo -j, default 4), THREADS (test threads, default 4), RAPP_LINUX_TEST_BASE (default ubuntu:22.04),
# RAPP_LINUX_TEST_STEPS (default "clippy service term testkit"), RAPP_LINUX_TESTKIT (the testkit test files).
# Cargo's registry and target dir live in Docker volumes rapp-linux-test-cargo / -target (never a checkout's rust/target).
set -euo pipefail
cd "$(dirname "$0")/.."
require=0
for a in "$@"; do
    case $a in
        --require) require=1 ;;
        *) echo "usage: $0 [--require]" >&2; exit 2 ;;
    esac
done
if ! command -v docker >/dev/null 2>&1 || ! docker info >/dev/null 2>&1; then
    echo "######## SKIPPED linux tests: Docker is not running (colima start)"
    exit $require
fi
export PATH="$HOME/.cargo/bin:$PATH"
rust=${RAPP_RUST_VERSION:-$( (rustc --version 2>/dev/null || true) | awk '{print $2}')}
rust=${rust:-1.99.1}
base=${RAPP_LINUX_TEST_BASE:-ubuntu:22.04}
# The tag carries the Dockerfile's hash: a changed Dockerfile builds a new image instead of reusing the old one.
image="rapp-linux-test:${base#*:}-$rust-$(git hash-object scripts/linux-headless/Dockerfile.test | cut -c1-8)"
if ! docker image inspect "$image" >/dev/null 2>&1; then
    echo "== build image $image"
    nice -n 19 docker build --platform linux/arm64 --build-arg "BASE=$base" --build-arg "RUST_VERSION=$rust" \
        -t "$image" -f scripts/linux-headless/Dockerfile.test scripts/linux-headless
fi
src=$(git stash create 2>/dev/null || true)
src=${src:-HEAD}
work=$(mktemp -d "$HOME/.rapp-linux-test.XXXXXX")   # colima shares only $HOME
trap 'rm -rf "$work"' EXIT
git archive --format=tar -o "$work/src.tar" "$src"
echo "== $(git rev-parse --short HEAD)$([[ $src == HEAD ]] || echo ' + uncommitted changes') in $image (-j ${JOBS:-4}, ${THREADS:-4} test threads)"
testkit=${RAPP_LINUX_TESTKIT:-host_component host_adopt lesson_used risk_card exec_gates term_cmds term_cmds_far}
start=$SECONDS
status=0
docker run --rm --platform linux/arm64 --init \
    -v rapp-linux-test-cargo:/opt/cargo/registry -v rapp-linux-test-target:/target -v "$work:/work:ro" \
    -e CARGO_TARGET_DIR=/target -e "JOBS=${JOBS:-4}" -e "RUST_TEST_THREADS=${THREADS:-4}" \
    -e "STEPS=${RAPP_LINUX_TEST_STEPS:-clippy service term testkit}" -e "TESTKIT=$testkit" \
    "$image" bash -uo pipefail -c '
        mkdir -p /tmp/src && tar -xf /work/src.tar -C /tmp/src && cd /tmp/src/rust
        failed=
        step() {
            local name=$1 t=$SECONDS; shift
            case " $STEPS " in *" ${name%%-*} "*) ;; *) return 0 ;; esac
            echo "######## $name"
            if nice -n 10 "$@"; then echo "######## $name: ok ($((SECONDS - t)) s)"
            else echo "######## $name: FAILED ($((SECONDS - t)) s)"; failed="$failed $name"; fi
        }
        step clippy cargo clippy -j "$JOBS" --locked -p rapp-service -p rapp-term -p rapp-cli -p rapp-testkit \
            --features rapp-service/headless --all-targets -- -D warnings
        step service cargo test -j "$JOBS" --locked -p rapp-service --features headless --lib
        step term cargo test -j "$JOBS" --locked -p rapp-term --lib
        step term-tmux cargo test -j "$JOBS" --locked -p rapp-term --test serve a_linux_without_a_desktop_lists_tmux_alone \
            -- --exact
        args=(); for t in $TESTKIT; do args+=(--test "$t"); done
        step testkit cargo test -j "$JOBS" --locked --no-fail-fast -p rapp-testkit "${args[@]}"
        if [ -n "$failed" ]; then echo "######## FAILED:$failed"; exit 1; fi
        echo "######## all passed"
    ' || status=$?
echo "== $((SECONDS - start)) s in the container"
exit $status
