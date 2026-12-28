#!/usr/bin/env bash
# The Windows and Linux canvas shells' shared rules (gui/desktop/canvas_rules.h) and the Windows reader's
# (gui/desktop/reader_rules.h, SF-261228-01): builds and runs their tests.
# Runs on the Mac and on Linux; needs only a C++17 compiler.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/rapp-canvas-rules.XXXXXX")
trap 'rm -rf "$work"' EXIT
"${CXX:-c++}" -std=c++17 -Wall -Wextra -Werror -Igui/desktop gui/desktop/tests/canvas_rules_test.cc -o "$work/t"
TMPDIR="$work" "$work/t"
"${CXX:-c++}" -std=c++17 -Wall -Wextra -Werror -Igui/desktop gui/desktop/tests/reader_rules_test.cc -o "$work/r"
TMPDIR="$work" "$work/r"
