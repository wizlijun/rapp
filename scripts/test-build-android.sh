#!/bin/bash
# Tests for scripts/build-android.sh (argument and key checks, none of which reach Gradle)
# and scripts/android-keygen.sh (against a temp dir, never ~/.rapp). A fake cargo records
# whether the build got that far. Last line: ALL OK.
set -euo pipefail
cd "$(dirname "$0")/.."

check() {
    local name=$1
    shift
    if ! "$@"; then
        echo "FAIL: $name" >&2
        exit 1
    fi
}
eq() { [ "$1" = "$2" ]; }
not() { ! "$@"; }

T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
printf '#!/bin/sh\ntouch "%s/cargo-ran"\nexit 1\n' "$T" >"$T/cargo"
chmod +x "$T/cargo"

bad_usage() { CARGO=$T/cargo bash scripts/build-android.sh bogus >/dev/null 2>&1; [ $? = 2 ]; }
check "unknown mode is exit 2" bad_usage
bad_speech() { RAPP_SPEECH=bogus CARGO=$T/cargo bash scripts/build-android.sh debug >/dev/null 2>&1; [ $? = 2 ]; }
check "unknown RAPP_SPEECH is exit 2" bad_speech
half_override() { CARGO=$T/cargo bash scripts/build-android.sh debug --build-name 0.0.1 >/dev/null 2>&1; [ $? = 2 ]; }
check "--build-name without --build-number is exit 2" half_override
no_key() {
    local err rc=0
    rm -f "$T/cargo-ran"
    err=$(RAPP_ANDROID_KEY_PROPS=$T/none.properties CARGO=$T/cargo bash scripts/build-android.sh release 2>&1 >/dev/null) || rc=$?
    [ "$rc" = 1 ] && [[ $err == *没有发版密钥* ]] && [ ! -e "$T/cargo-ran" ]
}
check "release without the key fails before building" no_key
no_store() {
    local err rc=0
    rm -f "$T/cargo-ran"
    printf 'storeFile=%s\n' "$T/missing.jks" >"$T/p.properties"
    err=$(RAPP_ANDROID_KEY_PROPS=$T/p.properties CARGO=$T/cargo bash scripts/build-android.sh release 2>&1 >/dev/null) || rc=$?
    [ "$rc" = 1 ] && [[ $err == *没有发版密钥* ]] && [ ! -e "$T/cargo-ran" ]
}
check "release with a properties file but no keystore fails the same way" no_store
no_ndk() {
    local err rc=0
    rm -f "$T/cargo-ran"
    err=$(ANDROID_NDK_HOME=$T/nondk CARGO=$T/cargo bash scripts/build-android.sh debug 2>&1 >/dev/null) || rc=$?
    [ "$rc" = 1 ] && [[ $err == *找不到\ NDK* ]] && [ ! -e "$T/cargo-ran" ]
}
check "missing NDK is a clear message" no_ndk
# fake JDKs: <dir>/bin/java prints a `java -version` banner for the given major
fake_jdk() {
    mkdir -p "$1/bin"
    printf '#!/bin/sh\necho '\''openjdk version "%s" 2026-09-15'\'' >&2\n' "$2" >"$1/bin/java"
    chmod +x "$1/bin/java"
}
fake_jdk "$T/jdk27" 27
fake_jdk "$T/jdk21" 21.0.9
jdk_too_new() {
    local err rc=0
    rm -f "$T/cargo-ran"
    err=$(JAVA_HOME=$T/jdk27 RAPP_JDK21=$T/nojdk21 CARGO=$T/cargo bash scripts/build-android.sh debug 2>&1 >/dev/null) || rc=$?
    [ "$rc" = 1 ] && [[ $err == *"JDK 27 太新，AGP 要 17–21"* ]] && [ ! -e "$T/cargo-ran" ]
}
check "JDK 27 without openjdk@21 is a clear message" jdk_too_new
jdk_switch() {
    local err rc=0
    rm -f "$T/cargo-ran"
    err=$(JAVA_HOME=$T/jdk27 RAPP_JDK21=$T/jdk21 ANDROID_NDK_HOME=$T/nondk CARGO=$T/cargo bash scripts/build-android.sh debug 2>&1 >/dev/null) || rc=$?
    [ "$rc" = 1 ] && [[ $err == *"这次改用 $T/jdk21"* ]] && [[ $err != *太新* ]] && [[ $err == *找不到\ NDK* ]]
}
check "JDK 27 with openjdk@21 present switches to 21" jdk_switch
keygen() {
    local out pw
    out=$(bash scripts/android-keygen.sh "$T/k") || return 1
    pw=$(sed -n 's/^storePassword=//p' "$T/k/android-release.properties")
    [ -n "$pw" ] && [[ $out != *"$pw"* ]] &&
        [ "$(stat -f %Lp "$T/k/android-release.properties")" = 600 ] &&
        [ "$(stat -f %Lp "$T/k/android-release.jks")" = 600 ] &&
        [ "$(stat -f %Lp "$T/k")" = 700 ] &&
        [[ $out == *SHA256* ]] &&
        /usr/bin/grep -q '^keyAlias=rapp$' "$T/k/android-release.properties"
}
check "keygen writes 600 files and never prints the password" keygen
keygen_again() {
    local before
    before=$(shasum "$T/k/android-release.jks")
    ! bash scripts/android-keygen.sh "$T/k" >/dev/null 2>&1 && [ "$(shasum "$T/k/android-release.jks")" = "$before" ]
}
check "keygen refuses to overwrite" keygen_again

echo "ALL OK"
