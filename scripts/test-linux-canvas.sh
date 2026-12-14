#!/usr/bin/env bash
# Native Linux WebKitGTK canvas shell tests (canvas plan D, Tasks 8-9).
set -euo pipefail
cd "$(dirname "$0")/.."

ephemeral="$PWD/gui/linux/flutter/ephemeral"
work=$(mktemp -d /tmp/rapp-canvas-test.XXXXXX)
desktop_pid=
mkdir -m 700 "$work/runtime"
cleanup() {
  if [[ -n "$desktop_pid" ]]; then
    kill "$desktop_pid" 2>/dev/null || true
    wait "$desktop_pid" 2>/dev/null || true
  fi
  rm -rf "$work"
}
trap cleanup EXIT

CXX=${CXX:-c++}
"$CXX" -std=c++17 -fPIC -shared -Wall -Wextra -Werror \
  gui/linux/runner/canvas/rapp_canvas_web.cc \
  -Igui/linux/runner -Igui/desktop -I"$ephemeral" \
  $(pkg-config --cflags --libs gtk+-3.0 webkit2gtk-4.1) \
  -L"$ephemeral" -lflutter_linux_gtk -Wl,-rpath,"$ephemeral" \
  -o "$work/librapp_canvas.so"

"$CXX" -std=c++17 -Wall -Wextra -Werror \
  gui/linux/runner/tests/canvas_web_test.cc \
  gui/linux/runner/rapp_canvas.cc \
  -Igui/linux/runner -Igui/desktop -I"$ephemeral" \
  $(pkg-config --cflags --libs gtk+-3.0 webkit2gtk-4.1) \
  -L"$ephemeral" -lflutter_linux_gtk -Wl,-rpath,"$ephemeral" -ldl \
  -o "$work/canvas_web_test"

export RAPP_CANVAS_LIB="$work/librapp_canvas.so"
export RAPP_CANVAS_ROOT="$PWD/gui/assets/pages/canvas"
export RAPP_CANVAS_SCENE="$PWD/docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.scene.canvas"
export NO_AT_BRIDGE=1
export GTK_A11Y=none
export GIO_USE_VFS=local
export G_DEBUG=fatal-criticals

if command -v xvfb-run >/dev/null 2>&1; then
  WEBKIT_DISABLE_DMABUF_RENDERER=1 \
    xvfb-run -a dbus-run-session -- "$work/canvas_web_test"
elif command -v broadwayd >/dev/null 2>&1; then
  display=:$((100 + $$ % 50000))
  env XDG_RUNTIME_DIR="$work/runtime" broadwayd --unixsocket="$work/http.sock" "$display" > "$work/broadway.log" 2>&1 &
  desktop_pid=$!
  for ((i=0; i<50; i++)); do
    [[ -S "$work/http.sock" ]] && break
    if ! kill -0 "$desktop_pid" 2>/dev/null; then
      cat "$work/broadway.log" >&2
      exit 1
    fi
    sleep 0.02
  done
  dbus-run-session -- env -u DISPLAY -u WAYLAND_DISPLAY \
    GDK_BACKEND=broadway BROADWAY_DISPLAY="$display" \
    XDG_RUNTIME_DIR="$work/runtime" \
    WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 \
    "$work/canvas_web_test"
else
  WEBKIT_DISABLE_DMABUF_RENDERER=1 \
    dbus-run-session -- "$work/canvas_web_test"
fi
