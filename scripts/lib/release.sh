#!/bin/bash
# Release manifest helpers (sourced by package-macos.sh and test-package.sh).

# Escape a string for use inside a JSON string literal.
json_escape() {
    local s=$1 out="" c i n=${#1} code
    for ((i = 0; i < n; i++)); do
        c=${s:i:1}
        case "$c" in
        '\') out+='\\' ;;
        '"') out+='\"' ;;
        $'\n') out+='\n' ;;
        $'\t') out+='\t' ;;
        $'\r') out+='\r' ;;
        *)
            # Bytes >= 0x80 (UTF-8) print as negative or large values: pass them through.
            code=$(printf '%d' "'$c" 2>/dev/null || echo 255)
            if [ "$code" -ge 0 ] && [ "$code" -lt 32 ]; then
                out+=$(printf '\\u%04x' "$code")
            else
                out+=$c
            fi
            ;;
        esac
    done
    printf '%s' "$out"
}

# write_manifest <out> <version> <url> <sha256> <size> <notes> [<platform>] <published_at> [<apk_url> <apk_sha256> <apk_size>]
# The three apk arguments come together or not at all.
# RAPP_HOST_NOTE (reliability step 1 §5.2): one line for the Host to act on once it is on this version, written as
# "host"; unset or empty, the manifest has no "host" and is byte for byte what it was.
write_manifest() {
    local out=$1 version=$2 url=$3 sha=$4 size=$5 notes=$6 platform at
    local apk_url="" apk_sha="" apk_size="" apk_item="" host_item=""
    case "${7-}" in
    [0-9][0-9][0-9][0-9]-*)
        platform="macos-arm64"
        at=$7
        apk_url=${8-}
        apk_sha=${9-}
        apk_size=${10-}
        ;;
    *)
        if [ "$#" -ge 8 ]; then
            platform=$7
            at=$8
            apk_url=${9-}
            apk_sha=${10-}
            apk_size=${11-}
        else
            platform="macos-arm64"
            at=${7-}
        fi
        ;;
    esac
    if [ -n "$apk_url$apk_sha$apk_size" ]; then
        if [ -z "$apk_url" ] || [ -z "$apk_sha" ] || [ -z "$apk_size" ]; then
            echo "write_manifest: apk 的地址、哈希、大小要一起给" >&2
            return 1
        fi
        apk_item=$',\n    "android-arm64": {\n      "url": "'"$(json_escape "$apk_url")"$'",\n      "sha256": "'"$(json_escape "$apk_sha")"$'",\n      "size": '"$apk_size"$'\n    }'
    fi
    if [ -n "${RAPP_HOST_NOTE-}" ]; then
        host_item=$'\n  "host": "'"$(json_escape "$RAPP_HOST_NOTE")"'",'
    fi
    cat >"$out" <<JSON
{
  "version": "$(json_escape "$version")",
  "published_at": "$(json_escape "$at")",
  "notes": "$(json_escape "$notes")",$host_item
  "assets": {
    "$(json_escape "$platform")": {
      "url": "$(json_escape "$url")",
      "sha256": "$(json_escape "$sha")",
      "size": $size
    }$apk_item
  }
}
JSON
}

# add_manifest_asset <file> <platform> <url> <sha256> <size>: add or replace one asset entry in an existing
# latest.json (e.g. adding macos-x86_64 alongside macos-arm64 and android-arm64).
add_manifest_asset() {
    local file=$1 platform=$2 url=$3 sha=$4 size=$5
    if [ -z "$platform" ] || [ -z "$url" ] || [ -z "$sha" ] || [ -z "$size" ]; then
        echo "add_manifest_asset: 平台、地址、哈希、大小都要给" >&2
        return 1
    fi
    python3 - "$file" "$platform" "$url" "$sha" "$size" <<'PY'
import json, sys
path, platform, url, sha, size = sys.argv[1:]
with open(path, "r", encoding="utf-8") as f:
    doc = json.load(f)
assets = doc.setdefault("assets", {})
assets[platform] = {"url": url, "sha256": sha, "size": int(size)}
with open(path, "w", encoding="utf-8") as f:
    json.dump(doc, f, ensure_ascii=False, indent=2)
    f.write("\n")
PY
}

# apk_asset_check <apk> <version>: the file exists, is not empty, and is named
# rapp-<version>-android-arm64.apk.
apk_asset_check() {
    local apk=$1 version=$2
    if [ ! -f "$apk" ]; then
        echo "没有这个 APK：$apk" >&2
        return 1
    fi
    if [ ! -s "$apk" ]; then
        echo "APK 是空文件：$apk" >&2
        return 1
    fi
    if [ "$(basename "$apk")" != "rapp-$version-android-arm64.apk" ]; then
        echo "APK 文件名要是 rapp-$version-android-arm64.apk，现在是 $(basename "$apk")" >&2
        return 1
    fi
}

# headless_asset_check <tar.gz> <version>: the headless Linux ARM64 package of this version (headless design §6): its
# name, not empty, its -SHA256SUMS beside it and matching, and the one directory inside with the three programs.
headless_asset_check() {
    local tgz=$1 version=$2 want sums listing
    want="rapp-$version-linux-arm64-headless"
    if [ ! -s "$tgz" ]; then
        echo "没有这个无界面 Linux 包，或者是空的：$tgz" >&2
        return 1
    fi
    if [ "$(basename "$tgz")" != "$want.tar.gz" ]; then
        echo "无界面 Linux 包的文件名要是 $want.tar.gz，现在是 $(basename "$tgz")" >&2
        return 1
    fi
    sums="${tgz%.tar.gz}-SHA256SUMS"
    if [ ! -f "$sums" ] || [ "$(cut -d' ' -f1 "$sums")" != "$(shasum -a 256 "$tgz" | cut -d' ' -f1)" ]; then
        echo "无界面 Linux 包的 SHA256SUMS 没有或者对不上：$sums" >&2
        return 1
    fi
    listing=$(tar -tzf "$tgz" 2>/dev/null) || { echo "无界面 Linux 包解不开：$tgz" >&2; return 1; }
    for p in rapp-service rapp-term rapp-cli install.sh; do
        if ! printf '%s\n' "$listing" | grep -qx "$want/$p"; then
            echo "无界面 Linux 包里少了 $want/$p" >&2
            return 1
        fi
    done
    if printf '%s\n' "$listing" | grep -qv "^$want/"; then
        echo "无界面 Linux 包里有 $want/ 以外的东西" >&2
        return 1
    fi
}

# apk_badging_check <first line of aapt2 dump badging> <version> <code>
apk_badging_check() {
    local line=$1 version=$2 code=$3 name vcode
    name=$(printf '%s' "$line" | sed -n "s/.*versionName='\([^']*\)'.*/\1/p")
    vcode=$(printf '%s' "$line" | sed -n "s/.*versionCode='\([^']*\)'.*/\1/p")
    if [ "$name" != "$version" ]; then
        echo "APK 的 versionName 是 '$name'，pubspec 是 '$version'" >&2
        return 1
    fi
    if [ "$vcode" != "$code" ]; then
        echo "APK 的 versionCode 是 '$vcode'，pubspec 是 '$code'" >&2
        return 1
    fi
}

# apk_no_model_check <apk>: the APK bundles no speech model files: X-ASR's (.onnx, .ort) or WeChat's (.xnet,
# dict.decoder.utf8.txt). It carries the engine, librapp_speech_xasr.so; the user downloads the model.
# An APK unzip cannot list fails too.
apk_no_model_check() {
    local apk=$1 list
    if ! list=$(unzip -l "$apk" 2>&1); then
        echo "看不了 APK 里的文件：$apk" >&2
        return 1
    fi
    if printf '%s\n' "$list" | /usr/bin/grep -qE '\.xnet|dict\.decoder\.utf8\.txt|\.onnx|\.ort$'; then
        echo "APK 里带了离线语音模型文件，不能发：$apk" >&2
        return 1
    fi
}

# system_mode_on <postinstall> <out>: a copy of <postinstall> with `SYSTEM_MODE=0` turned into `SYSTEM_MODE=1`, for
# the system-mode test pkg (RAPP_PKG_SYSTEM=1). Fails, and leaves no <out>, when the switch line is not there.
system_mode_on() {
    sed 's/^SYSTEM_MODE=0$/SYSTEM_MODE=1/' "$1" >"$2" || return 1
    if ! grep -qx 'SYSTEM_MODE=1' "$2" || grep -q '^SYSTEM_MODE=0' "$2"; then
        rm -f "$2"
        echo "$1 里没有 SYSTEM_MODE=0 这一行，没法打系统方式的测试包" >&2
        return 1
    fi
    chmod 0755 "$2"
}

# roundtable_app_check <rapp-roundtable.app>: the round table's window that rapp.app carries in Contents/Helpers (rt-mac-pack
# spec §3). It is the public build: rApp is published, the owner's pictures are not. So: the bundle id
# app.rapp.roundtable, its program there, Contents/Resources/rapp-public.json saying "public": true (written by the
# round table's public build), and no picture or live model anywhere in Resources but the default theme's and the
# Recruit's, byte for byte as scripts/roundtable-art.json lists them (a copy of the round table's
# scripts/default-art.json; owner, 2026-12-31). With a picture in it, the pictures' licence must be too (LICENSE-PICTURES.md).
# A listed one that is missing is only said: older builds carry fewer.
# Prints the round table's version on success.
ROUNDTABLE_ART=${ROUNDTABLE_ART:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/roundtable-art.json}
roundtable_app_check() {
    local app=${1%/} id ver res f rel want lacks pics=0
    if [ ! -d "$app" ] || [ "$(basename "$app")" != rapp-roundtable.app ]; then
        echo "圆桌的包要是一个 rapp-roundtable.app 目录，现在是：$app" >&2
        return 1
    fi
    id=$(plutil -extract CFBundleIdentifier raw -o - "$app/Contents/Info.plist" 2>/dev/null || true)
    if [ "$id" != app.rapp.roundtable ]; then
        echo "圆桌的包 bundle id 要是 app.rapp.roundtable，现在是 '$id'" >&2
        return 1
    fi
    if [ ! -x "$app/Contents/MacOS/rapp-roundtable" ]; then
        echo "圆桌的包里没有 Contents/MacOS/rapp-roundtable" >&2
        return 1
    fi
    res=$app/Contents/Resources
    if [ "$(plutil -extract public raw -o - "$res/rapp-public.json" 2>/dev/null || true)" != true ]; then
        echo "圆桌的包不是公开版：Contents/Resources/rapp-public.json 没有，或者没写 \"public\": true（要用圆桌那边的公开版打包）" >&2
        return 1
    fi
    if ! plutil -convert xml1 -o /dev/null "$ROUNDTABLE_ART" 2>/dev/null; then
        echo "读不了自带图的名单：$ROUNDTABLE_ART" >&2
        return 1
    fi
    while IFS= read -r f; do
        rel=${f#"$res/"}
        # a dot in a name is a level to plutil, so the list is read as text
        want=$(sed -n "s|^ *\"$(printf '%s' "$rel" | sed 's/[][\\.*^$|]/\\&/g')\": *\"\([0-9a-f]\{64\}\)\".*|\1|p" "$ROUNDTABLE_ART")
        if [ -z "$want" ]; then
            echo "圆桌的包里有自带主题和新人以外的图：$rel（那可能是私有素材，公开版不能带）" >&2
            return 1
        fi
        if [ -L "$f" ] || [ "$(shasum -a 256 "$f" | cut -d' ' -f1)" != "$want" ]; then
            echo "圆桌的包里 $rel 和名单上的不一样（scripts/roundtable-art.json）" >&2
            return 1
        fi
        pics=$((pics + 1))
    done < <(find "$res" \( -type f -o -type l \) \( -iname '*.png' -o -iname '*.jpg' -o -iname '*.jpeg' -o -iname '*.webp' -o -iname '*.gif' -o -iname '*.avif' -o -iname '*.heic' -o -iname '*.tif' -o -iname '*.tiff' -o -iname '*.bmp' -o -iname '*.p2lrt' \) 2>/dev/null)
    if [ "$pics" != 0 ] && [ ! -s "$res/LICENSE-PICTURES.md" ]; then
        echo "圆桌的包里有图，却没有图的许可文件：Contents/Resources/LICENSE-PICTURES.md" >&2
        return 1
    fi
    lacks=$(sed -n 's/^ *"\([^"]*\)": *"[0-9a-f]\{64\}".*/\1/p' "$ROUNDTABLE_ART" | while IFS= read -r rel; do [ -f "$res/$rel" ] || echo "$rel"; done | wc -l | tr -d ' ')
    if [ "$lacks" != 0 ]; then
        echo "注意：圆桌的包里少了 $lacks 张自带的图（老的公开版不带默认主题）" >&2
    fi
    ver=$(plutil -extract CFBundleShortVersionString raw -o - "$app/Contents/Info.plist" 2>/dev/null || true)
    echo "${ver:-?}"
}
