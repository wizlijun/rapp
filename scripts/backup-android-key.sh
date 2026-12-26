#!/usr/bin/env bash
# 把安卓发版密钥拷一份到别处（可靠性决定记录 §7 第 0 步）。只拷、只核对，不打印内容。
#
#   scripts/backup-android-key.sh <目标目录>
#
# 目标目录要在发版这台 Mac 以外的地方：U 盘、另一台电脑挂上来的目录、加密的云盘目录。
# 拷的是 ~/.rapp/android-release.jks 和 ~/.rapp/android-release.properties（RAPP_KEY_DIR 可以换掉 ~/.rapp）。
# 目标里已经有同名文件且内容不同：停下，不覆盖。
set -euo pipefail

src="${RAPP_KEY_DIR:-$HOME/.rapp}"
dest="${1:-}"
if [ -z "$dest" ]; then
  echo "用法：$0 <目标目录>" >&2
  exit 2
fi
files=(android-release.jks android-release.properties)
for f in "${files[@]}"; do
  if [ ! -f "$src/$f" ]; then
    echo "没有 ${src}/${f}" >&2
    exit 1
  fi
done
mkdir -p "$dest"
src_real="$(cd "$src" && pwd -P)"
dest_real="$(cd "$dest" && pwd -P)"
if [ "$src_real" = "$dest_real" ]; then
  echo "目标就是 ${src} 本身，换一个地方" >&2
  exit 1
fi
repo="$(cd "$(dirname "$0")/.." && pwd -P)"
case "$dest_real/" in
  "$repo"/*) rmdir "$dest" 2>/dev/null || true; echo "目标在仓库里（${repo}），密钥不能进仓库" >&2; exit 1 ;;
esac

sum() { shasum -a 256 "$1" | cut -d' ' -f1; }
for f in "${files[@]}"; do
  if [ -e "$dest/$f" ] && [ "$(sum "$src/$f")" != "$(sum "$dest/$f")" ]; then
    echo "${dest}/${f} 已经有了，内容不一样；没有覆盖。先看看哪一份是对的" >&2
    exit 1
  fi
done
umask 077
for f in "${files[@]}"; do
  cp -p "$src/$f" "$dest/$f"
  chmod 600 "$dest/$f"
  if [ "$(sum "$src/$f")" != "$(sum "$dest/$f")" ]; then
    echo "${f} 拷过去以后对不上，再试一次" >&2
    exit 1
  fi
done
echo "已拷到 ${dest_real}：${files[*]}，核对一致"
echo "这两个文件在那里也要只有你自己能读；别放进 git、聊天记录或不加密的网盘"
