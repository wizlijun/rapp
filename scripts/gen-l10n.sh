#!/bin/sh
# Generates the app's words from the ARB files (i18n spec §2.1). English is the template (<dir>_en.arb holds every
# message and its @metadata); 中文 and 日本語 are its translations. one class per directory under gui/lib/l10n/,
# named after it (ui_a → UiAL10n, in ui_a/ui_a_l10n.dart). Code reads them through gui/lib/l10n/words.dart
# (context.uiAWords), which falls back to Chinese where an app has no delegates (widget tests). Run it after editing an ARB file; commit the .dart it writes.
#   scripts/gen-l10n.sh            every directory
#   scripts/gen-l10n.sh ui_a pages only these (a slice regenerates only its own)
set -eu
cd "$(dirname "$0")/../gui"
FLUTTER=${FLUTTER:-flutter}
command -v "$FLUTTER" >/dev/null 2>&1 || FLUTTER="$HOME/development/flutter/bin/flutter"
if [ $# -eq 0 ]; then
  set -- $(cd lib/l10n && for d in */; do echo "${d%/}"; done)
fi
for d in "$@"; do
  [ -f "lib/l10n/$d/${d}_en.arb" ] || { echo "no lib/l10n/$d/${d}_en.arb" >&2; exit 1; }
  class=$(echo "$d" | awk -F_ '{for (i = 1; i <= NF; i++) printf "%s%s", toupper(substr($i, 1, 1)), substr($i, 2)}')L10n
  "$FLUTTER" gen-l10n --arb-dir "lib/l10n/$d" --template-arb-file "${d}_en.arb" --output-dir "lib/l10n/$d" \
    --output-localization-file "${d}_l10n.dart" --output-class "$class"
  echo "lib/l10n/$d → $class"
done
