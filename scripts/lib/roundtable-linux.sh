# roundtable_dir_check <dir>: the round table's window that the Linux desktop package carries in <bundle>/roundtable
# (linux-parity #7), where rApp looks for it (gui/lib/roundtable/knights_window.dart knightsCandidates). The Mac's rules
# (scripts/lib/release.sh roundtable_app_check), for a folder: the round table's public Linux build (its
# scripts/build-public.sh linux-x86_64 / linux-arm64), with the program rapp-roundtable, rapp-public.json saying
# "public": true, and no picture or live model but the default theme's and the Recruit's, byte for byte as
# scripts/roundtable-art.json lists them; with a picture in it, LICENSE-PICTURES.md too. A listed one that is missing is
# only said: older builds carry fewer. Prints the round table's version (rapp-public.json's "version", else "?").
# Needs bash and python3 (Linux or macOS).
ROUNDTABLE_ART=${ROUNDTABLE_ART:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/roundtable-art.json}
_rt_sha() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
roundtable_dir_check() {
    local dir=${1%/} f rel want ver lacks pics=0
    if [ ! -d "$dir" ]; then
        echo "圆桌要是一个目录（圆桌公开版的 Linux 产物），现在是：$dir" >&2
        return 1
    fi
    if [ ! -f "$dir/rapp-roundtable" ] || [ ! -x "$dir/rapp-roundtable" ]; then
        echo "圆桌目录里没有能运行的 rapp-roundtable：$dir" >&2
        return 1
    fi
    ver=$(python3 -c 'import json, sys
d = json.load(open(sys.argv[1]))
print(str(d.get("version") or "?") if d.get("public") is True else "")' "$dir/rapp-public.json" 2>/dev/null || true)
    if [ -z "$ver" ]; then
        echo "圆桌不是公开版：rapp-public.json 没有，或者没写 \"public\": true（要用圆桌那边的公开版打包）" >&2
        return 1
    fi
    if ! python3 -c 'import json, sys; json.load(open(sys.argv[1]))' "$ROUNDTABLE_ART" 2>/dev/null; then
        echo "读不了自带图的名单：$ROUNDTABLE_ART" >&2
        return 1
    fi
    while IFS= read -r f; do
        rel=${f#"$dir/"}
        want=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1])).get(sys.argv[2], ""))' "$ROUNDTABLE_ART" "$rel")
        if [ -z "$want" ]; then
            echo "圆桌里有自带主题和新人以外的图：${rel}（那可能是私有素材，公开版不能带）" >&2
            return 1
        fi
        if [ -L "$f" ] || [ "$(_rt_sha "$f")" != "$want" ]; then
            echo "圆桌里 $rel 和名单上的不一样（scripts/roundtable-art.json）" >&2
            return 1
        fi
        pics=$((pics + 1))
    done < <(find "$dir" \( -type f -o -type l \) \( -iname '*.png' -o -iname '*.jpg' -o -iname '*.jpeg' -o -iname '*.webp' -o -iname '*.gif' -o -iname '*.avif' -o -iname '*.heic' -o -iname '*.tif' -o -iname '*.tiff' -o -iname '*.bmp' -o -iname '*.p2lrt' \) 2>/dev/null)
    if [ "$pics" != 0 ] && [ ! -s "$dir/LICENSE-PICTURES.md" ]; then
        echo "圆桌里有图，却没有图的许可文件：LICENSE-PICTURES.md" >&2
        return 1
    fi
    lacks=$(python3 -c 'import json, os, sys
print(sum(not os.path.isfile(os.path.join(sys.argv[2], k)) for k in json.load(open(sys.argv[1]))))' "$ROUNDTABLE_ART" "$dir")
    if [ "$lacks" != 0 ]; then
        echo "注意：圆桌里少了 $lacks 张自带的图（老的公开版带得少）" >&2
    fi
    echo "$ver"
}
