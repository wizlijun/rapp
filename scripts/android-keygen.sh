#!/usr/bin/env bash
# Make the Android release signing key. Usage: android-keygen.sh [<dir>]   (default $HOME/.rapp)
# Writes <dir>/android-release.jks and <dir>/android-release.properties (both 600, dir 700).
# Refuses if either already exists. Prints the two paths and the certificate's SHA-256,
# never the password.
set -euo pipefail
umask 077
dir="${1:-$HOME/.rapp}"
jks="$dir/android-release.jks"
props="$dir/android-release.properties"
if [ -z "${JAVA_HOME:-}" ]; then
  export JAVA_HOME=/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home
fi
keytool="$JAVA_HOME/bin/keytool"
[ -x "$keytool" ] || { echo "找不到 keytool：${keytool}（装 openjdk@21，或设 JAVA_HOME）" >&2; exit 1; }

for f in "$jks" "$props"; do
  if [ -e "$f" ]; then
    echo "已经有发版密钥：${f}，不覆盖" >&2
    exit 1
  fi
done

mkdir -p "$dir" && chmod 700 "$dir"
dir="$(cd "$dir" && pwd)"
jks="$dir/android-release.jks"
props="$dir/android-release.properties"

RAPP_KEY_PW=$(openssl rand -hex 24)
export RAPP_KEY_PW
# PKCS12: the key password must equal the store password, so one password for both.
"$keytool" -genkeypair -storetype PKCS12 -keystore "$jks" \
  -alias rapp -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=rApp" \
  -storepass:env RAPP_KEY_PW -keypass:env RAPP_KEY_PW >/dev/null 2>&1 ||
  { rm -f "$jks"; echo "keytool 没能生成密钥：$jks" >&2; exit 1; }
printf 'storeFile=%s\nstorePassword=%s\nkeyAlias=rapp\nkeyPassword=%s\n' "$jks" "$RAPP_KEY_PW" "$RAPP_KEY_PW" >"$props"
chmod 600 "$jks" "$props"

echo "$jks"
echo "$props"
"$keytool" -list -v -keystore "$jks" -storepass:env RAPP_KEY_PW | /usr/bin/grep 'SHA256:'
echo "把这两个文件另存一份到这台 Mac 以外的地方；丢了以后的版本就装不上去，用户只能卸载重装。"
