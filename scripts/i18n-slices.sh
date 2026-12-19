#!/bin/bash
# The translation slices (i18n spec §4): which files each one owns, how many lines with Chinese strings they hold, and
# a check that no file is in two slices and every gui/lib Dart file with Chinese strings is in one.
#   scripts/i18n-slices.sh          the table and the checks
#   scripts/i18n-slices.sh files S3 the files of one slice
set -euo pipefail
cd "$(dirname "$0")/.."
CJK='[\p{Han}\p{Hiragana}\p{Katakana}]'

# One function per slice: prints its files, one per line, relative to the repo root.
s1() { ls gui/lib/ui/[a-l]*.dart; }
s2() { ls gui/lib/ui/[m-z]*.dart; }
s3() {
  ls gui/lib/*.dart | grep -v -e '^gui/lib/service_client.dart$' -e '^gui/lib/components_model.dart$'
  find gui/lib/state gui/lib/pos gui/lib/dev gui/lib/demo gui/lib/quick gui/lib/files gui/lib/history -name '*.dart'
  ls gui/assets/app_profiles.json gui/assets/state_rules.json
}
s4() { find gui/lib/pages gui/lib/app_lock -name '*.dart'; }
s5() { find gui/lib/embed gui/lib/term -name '*.dart'; }
s6() { find gui/lib/phone gui/lib/layout gui/lib/view gui/lib/canvas -name '*.dart'; }
s7() {
  find Sources -name '*.swift'
  find gui/macos/Runner gui/ios/Runner gui/darwin -name '*.swift' -o -name '*.m' -o -name '*.mm' -o -name '*.h' 2>/dev/null | grep -v '/Sumi/' || true
  find gui/android/app/src -name '*.kt' -o -name '*.xml'
  find gui/linux/runner -maxdepth 1 -name '*.cc' -o -maxdepth 1 -name '*.h'
  find gui/windows/runner -name '*.cpp' -o -name '*.h' -o -name '*.rc' 2>/dev/null || true
  ls installer/windows/rapp.iss scripts/pkg/postinstall
  find scripts/linux scripts/linux-headless -type f 2>/dev/null || true
}
s8() {
  ls gui/lib/service_client.dart gui/lib/components_model.dart
  find rust/service/src rust/client-core/src rust/host-core/src rust/hub/src rust/svc-macos/src rust/svc-windows/src \
    rust/speech-linux/src rust/speech-wx/src rust/applock/src rust/update/src rust/term/src rust/canvas/src \
    rust/client-gtk/src -name '*.rs' -not -path '*/tests/*'
}
# Each slice's own words (ARB files and generated classes), never another's.
words() {
  case $1 in
    s1) echo gui/lib/l10n/ui_a ;; s2) echo gui/lib/l10n/ui_m ;; s3) echo gui/lib/l10n/root ;; s4) echo gui/lib/l10n/pages ;;
    s5) echo gui/lib/l10n/embed ;; s6) echo gui/lib/l10n/phone ;; s7) echo gui/macos/Runner/InfoPlist.xcstrings gui/ios/Runner/InfoPlist.xcstrings ;;
    s8) echo gui/lib/l10n/service ;;
  esac
}
SLICES="s1 s2 s3 s4 s5 s6 s7 s8"

if [ "${1:-}" = files ]; then "$(echo "$2" | tr 'S' 's')" | sort; exit; fi

lines() { # lines with a Chinese string in the given files, comments and #[cfg(test)] modules left out
  local n=0 f
  while read -r f; do
    [ -f "$f" ] || continue
    n=$((n + $(awk '/#\[cfg\(test\)\]/{exit} {print}' "$f" | rg --pcre2 "[\"'][^\"'\n]*$CJK|>[^<]*$CJK|$CJK" \
      | rg --pcre2 -v '^\s*(//|///|/\*|\*|#|<!--)' | wc -l)))
  done
  echo $n
}

printf '%-4s %6s %8s %8s  %s\n' slice files with-zh zh-lines words
all=$(mktemp)
for s in $SLICES; do
  $s | sort > "$all.$s"
  cat "$all.$s" >> "$all"
  with=$(while read -r f; do if rg -q --pcre2 "$CJK" "$f"; then echo "$f"; fi; done < "$all.$s" | wc -l)
  printf '%-4s %6s %8s %8s  %s\n' "$(echo $s | tr s S)" "$(wc -l < "$all.$s")" "$with" "$(lines < "$all.$s")" "$(words $s)"
done
dup=$(sort "$all" | uniq -d)
if [ -n "$dup" ]; then echo "in two slices:"; echo "$dup"; exit 1; fi
echo "no file is in two slices"
miss=$(rg -l --pcre2 "['\"][^'\"\n]*$CJK" gui/lib -g '*.dart' -g '!gui/lib/l10n/**' | sort | comm -23 - <(sort -u "$all"))
if [ -n "$miss" ]; then echo "gui/lib files with Chinese in no slice:"; echo "$miss"; exit 1; fi
echo "every gui/lib file with Chinese strings is in a slice"
rm -f "$all" "$all".s*
