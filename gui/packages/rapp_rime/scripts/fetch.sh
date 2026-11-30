#!/bin/bash
# Fetch librime, the OpenCC tables and the 雾凇 (rime-ice) shared data for the plugin.
#   fetch.sh            iOS: static xcframeworks + headers + RimeData in the Swift package
#   fetch.sh --android  Android: fcitx5-android's prebuilt static libs (arm64-v8a) + headers + RimeData assets
# Everything lands in git-ignored directories; every download is checked against a pinned sha256.
# Idempotent: when the expanded tree matches the recorded stamp it exits at once.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
v=$here/vendor
target=ios
again=""
[ "${1:-}" = "--android" ] && target=android again=" --android"

KIT_URL=https://github.com/thomfang/LibrimeKit-iOS/releases/download/v0.2.2/Frameworks.tgz
KIT_SHA=43a0921538827fedb2679e5d26bb389dec3759d44ccdcfd439e8ec21a7f93223
# Only its share/opencc tables are used. A tagged release (librime 1.16.1, the version LibrimeKit-iOS v0.2.2
# bundles), never the rolling `latest` nightly, whose asset names change when it moves.
DEPS_URL=https://github.com/rime/librime/releases/download/1.16.1/rime-deps-de4700e-macOS-universal.tar.bz2
DEPS_SHA=087e753056f092f644cc4a470f64ecf2cd9de18e684b220e0588f86f6b91dfcc
ICE_COMMIT=927e1cf1d3eeb9bf4be85e3f684dba4dd485b6f6
ICE_URL=https://codeload.github.com/iDvel/rime-ice/tar.gz/$ICE_COMMIT
ICE_SHA=3c78386c45eba9bada065300e3e2ffcbc267d50e839892a34fa3116eae9e1817
# Bump when the way the data is assembled changes (not the sources); it is part of distribution_version.
DATA_REV=1

# Android: fcitx5-android/prebuilt at a fixed commit (librime 1.16.1 with lua/octagram/predict, boost 1.90).
PREBUILT_COMMIT=3f987c60ae14
PREBUILT_URL=https://raw.githubusercontent.com/fcitx5-android/prebuilt/$PREBUILT_COMMIT
PREBUILT=(
  "librime/arm64-v8a/lib/librime.a 27c157d9080fabf5ab0261d3fdb40e02ba0c177c3db24196f7c5217e6be72db8"
  "librime/arm64-v8a/include/rime_api.h 6eb5629162c44761e7b878f1b122f464de5c8685bd3cd5ac1e8519badc6d6424"
  "librime/arm64-v8a/include/rime_api_deprecated.h 21625c4e16480a4540939299a002f21b11150bb10b69f5331e1580875ac63341"
  "librime/arm64-v8a/include/rime_api_stdbool.h f5a64254e98c1c12ce6628f5d540bcd4e4b542ec287b4873c0b0ce4ed1bece99"
  "librime/arm64-v8a/include/rime_levers_api.h b2ec30a89125f0fe5e91ea6cb209e8ae71e5f67fa87bc3d4a1dd3be3b5753b5a"
  "boost/arm64-v8a/lib/libboost_container.a d66e6f9d08cf6069afcf2223306aaf65358b1e4472fdcefb527c87b63d7e510f"
  "boost/arm64-v8a/lib/libboost_iostreams.a 9f8e802d8f1d246e70452feb03f9446d9b0111ccbbfdf3c074f3fd9959e0afef"
  "boost/arm64-v8a/lib/libboost_random.a bc6f6786b396c004b36867ffba184e7424117170e2a1c2c0d0ee678e786d4c0d"
  "glog/arm64-v8a/lib/libglog.a e795b0f687fa221bf1f4d24718b06c5c347859ba9e2a4cfe9f92469f23ffd27d"
  "leveldb/arm64-v8a/lib/libleveldb.a e070afd4eff2392a96976a17c69c66694d6f891ac0177a96b91e9edb4cf6781a"
  "lua/arm64-v8a/lib/liblua_static.a 4429c503ae46688c3a66e76447e1543dd761988d885e5d22d636c5b88292c814"
  "marisa/arm64-v8a/lib/libmarisa.a 572eae47d67aa6915a999658ab7671c99430c9446f8813615a19a0c53dc777a6"
  "opencc/arm64-v8a/lib/libopencc.a e5f889175425165c4a78d9ecee9b3cd90b0daba15764c0813a2888a725b633e7"
  "yaml-cpp/arm64-v8a/lib/libyaml-cpp.a 5a3a443dd099e543db6e5a79f1bd01258b52c379d4c20394ae81396c8a941ba0"
  "zstd/arm64-v8a/lib/libzstd.a f67d48f9d60c9f670d2c3a6235cd80e8372df28821bee62911c1d2a0d36bb1ec"
)

if [ $target = ios ]; then
  ios=$here/ios/rapp_rime
  fw=$ios/Frameworks
  inc=$ios/Sources/CRime/include
  data=$ios/Sources/rapp_rime/RimeData
  stampfile=$v/stamp
  stamp="$KIT_SHA $DEPS_SHA $ICE_SHA $DATA_REV"
  ready() { [ -f "$fw/librime.xcframework/Info.plist" ] && [ -f "$inc/rime_api.h" ]; }
else
  pre=$here/android/prebuilt
  data=$here/android/src/main/assets/RimeData
  stampfile=$v/stamp-android
  stamp="$PREBUILT_COMMIT $(printf '%s\n' "${PREBUILT[@]}" | shasum -a 256 | cut -c1-16) $DEPS_SHA $ICE_SHA $DATA_REV"
  ready() { [ -f "$pre/librime/arm64-v8a/lib/librime.a" ] && [ -f "$pre/librime/arm64-v8a/include/rime_api.h" ]; }
fi

if [ -f "$stampfile" ] && [ "$(cat "$stampfile")" = "$stamp" ] && ready && [ -f "$data/rapp_rime_data_version" ]; then
  exit 0
fi

mkdir -p "$v/dl"
sha() { shasum -a 256 "$1" | cut -d' ' -f1; }
fetch() { # file url sha
  local f=$v/dl/$1
  if [ ! -s "$f" ]; then
    if ! curl -fsSL --retry 3 -m 900 -o "$f.part" "$2"; then
      rm -f "$f.part"
      echo "下载 $1 失败（没联网，或者 GitHub 连不上）：$2" >&2
      echo "联网后重跑：gui/packages/rapp_rime/scripts/fetch.sh${again}（或者直接重跑构建脚本）" >&2
      exit 1
    fi
    mv "$f.part" "$f"
  fi
  if [ "$(sha "$f")" != "$3" ]; then
    echo "sha256 mismatch for $1 (want $3); delete vendor/dl/$1 and rerun fetch.sh" >&2
    exit 1
  fi
}
deps=$(basename "$DEPS_URL") # named after the asset, so a cache of an older one is not mistaken for it
fetch "$deps" "$DEPS_URL" "$DEPS_SHA"
fetch rime-ice.tgz "$ICE_URL" "$ICE_SHA"

rm -f "$stampfile"
if [ $target = ios ]; then
  fetch librimekit.tgz "$KIT_URL" "$KIT_SHA"
  rm -rf "$fw"
  mkdir -p "$fw" "$inc"
  tar xzf "$v/dl/librimekit.tgz" -C "$fw"
  for h in rime_api.h rime_api_deprecated.h rime_api_stdbool.h rime_levers_api.h; do
    cp "$fw/librime.xcframework/ios-arm64/Headers/$h" "$inc/"
  done
else
  rm -rf "$pre"
  for entry in "${PREBUILT[@]}"; do
    path=${entry% *} want=${entry#* }
    name=$(echo "$path" | tr / _)
    fetch "$name" "$PREBUILT_URL/$path" "$want"
    mkdir -p "$(dirname "$pre/$path")"
    cp "$v/dl/$name" "$pre/$path"
  done
fi

# RimeData, the same for both platforms.
rm -rf "$v/src" "$data"
mkdir -p "$v/src/ice" "$v/src/deps" "$data"
tar xzf "$v/dl/rime-ice.tgz" -C "$v/src/ice" --strip-components 1
tar xjf "$v/dl/$deps" -C "$v/src/deps" share/opencc

# 雾凇: shared data only (no squirrel.yaml / weasel.yaml).
ice=$v/src/ice
for f in "$ice"/*.yaml "$ice"/*.txt "$ice"/LICENSE; do
  [ -e "$f" ] || continue
  case $(basename "$f") in squirrel.yaml | weasel.yaml) continue ;; esac
  cp "$f" "$data/"
done
for d in cn_dicts en_dicts lua; do cp -R "$ice/$d" "$data/$d"; done

# The iOS build's OpenCC is older than rime-ice's .json files (no "normalization", no TSCharactersExt), so write
# plain two-table configs, then lay rime-ice's own opencc/ over them.
mkdir -p "$data/opencc"
cp "$v/src/deps/share/opencc"/{TSPhrases,TSCharacters,STPhrases,STCharacters}.ocd2 "$data/opencc/"
cat >"$data/opencc/t2s.json" <<'JSON'
{"name": "t2s", "segmentation": {"type": "mmseg", "dict": {"type": "ocd2", "file": "TSPhrases.ocd2"}},
 "conversion_chain": [{"dict": {"type": "group", "dicts": [
   {"type": "ocd2", "file": "TSPhrases.ocd2"}, {"type": "ocd2", "file": "TSCharacters.ocd2"}]}}]}
JSON
cat >"$data/opencc/s2t.json" <<'JSON'
{"name": "s2t", "segmentation": {"type": "mmseg", "dict": {"type": "ocd2", "file": "STPhrases.ocd2"}},
 "conversion_chain": [{"dict": {"type": "group", "dicts": [
   {"type": "ocd2", "file": "STPhrases.ocd2"}, {"type": "ocd2", "file": "STCharacters.ocd2"}]}}]}
JSON
cp -R "$ice/opencc/." "$data/opencc/"

cat >"$data/default.custom.yaml" <<'YAML'
patch:
  schema_list:
    - schema: rime_ice
  menu/page_size: 9
YAML
echo "${ICE_COMMIT:0:7}-$DATA_REV" >"$data/rapp_rime_data_version"
# Android copies the assets out on first start; the list saves walking AssetManager (slow) at run time.
if [ $target = android ]; then
  (cd "$data" && find . -type f ! -name files.txt | sed 's|^\./||' | LC_ALL=C sort >files.txt)
fi

rm -rf "$v/src"
echo "$stamp" >"$stampfile"
if [ $target = ios ]; then du -sh "$fw" "$data"; else du -sh "$pre" "$data"; fi
