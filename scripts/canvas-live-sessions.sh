#!/bin/bash
# 刷新画布「在干活」：跑一次更新一次。参数见 scripts/canvas-live-sessions.py 的开头。
set -euo pipefail
exec python3 "$(cd "$(dirname "$0")" && pwd)/canvas-live-sessions.py" "$@"
