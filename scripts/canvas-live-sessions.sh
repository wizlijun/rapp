#!/bin/bash
# 刷新画布「在干活」「昨天今天接下来」，再刷新「bpml」：跑一次更新一次。参数见 scripts/canvas-live-sessions.py 的开头；
# bpml 只接 --dry-run（它的参数见 scripts/canvas-bpml.py 的开头）：不写 --project，本机仓库里放了
# canvas/templates/bpml-flow.yaml 的每个项目（rapp、hemory……）一次画完。bpml 出错不影响前两张，退出码按前两张算。
set -uo pipefail
dir="$(cd "$(dirname "$0")" && pwd)"
python3 "$dir/canvas-live-sessions.py" "$@"
code=$?
bpml=()
for a in "$@"; do
  if [ "$a" = "--dry-run" ]; then bpml+=(--dry-run); fi
done
python3 "$dir/canvas-bpml.py" ${bpml[@]+"${bpml[@]}"} >/dev/null || true
exit $code
