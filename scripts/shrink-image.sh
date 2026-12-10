#!/usr/bin/env bash
# Small copies of images for an AI session to look at. Usage: shrink-image.sh [--max <px>] <image>...
#   Prints one path per input, in order: the original when its long edge is already <= max (default 1600),
#   otherwise a downscaled PNG copy under ${TMPDIR:-/tmp}/rapp-view/. The original is never changed.
#   Why: once a session holds many images, the API rejects every request if any image has a side over 2000 px,
#   and the image stays in the history, so the session keeps failing. Read the printed path, not the original.
#   Tools, first one found: sips (macOS), ImageMagick (magick / convert), python3 with Pillow.
set -euo pipefail
usage() {
  echo "usage: shrink-image.sh [--max <px>] <image>..." >&2
  exit 2
}
max=1600
if [ "${1:-}" = "--max" ]; then
  [ $# -ge 2 ] || usage
  max="$2"
  shift 2
fi
case "$max" in '' | *[!0-9]*) usage ;; esac
[ "$max" -gt 0 ] && [ "$max" -le 2000 ] || { echo "shrink-image: --max must be 1..2000" >&2; exit 2; }
[ $# -gt 0 ] || usage

if command -v sips >/dev/null 2>&1; then
  tool=sips
elif command -v magick >/dev/null 2>&1; then
  tool=magick
elif command -v convert >/dev/null 2>&1 && command -v identify >/dev/null 2>&1; then
  tool=convert
elif python3 -c 'import PIL' >/dev/null 2>&1; then
  tool=pillow
else
  echo "shrink-image: need sips, ImageMagick, or python3 with Pillow" >&2
  exit 1
fi

# Prints "<width> <height>".
dims() {
  case "$tool" in
  sips) sips -g pixelWidth -g pixelHeight "$1" | awk '/pixelWidth/{w=$2} /pixelHeight/{h=$2} END{print w, h}' ;;
  magick) magick identify -format '%w %h\n' "$1[0]" ;;
  convert) identify -format '%w %h\n' "$1[0]" ;;
  pillow) python3 -c 'import sys; from PIL import Image; print(*Image.open(sys.argv[1]).size)' "$1" ;;
  esac
}

shrink() {
  case "$tool" in
  sips) sips -s format png -Z "$max" "$1" --out "$2" >/dev/null ;;
  magick) magick "$1[0]" -resize "${max}x${max}>" "$2" ;;
  convert) convert "$1[0]" -resize "${max}x${max}>" "$2" ;;
  pillow)
    python3 -c 'import sys; from PIL import Image; im = Image.open(sys.argv[1]); im.thumbnail((int(sys.argv[3]),) * 2); im.save(sys.argv[2])' "$1" "$2" "$max"
    ;;
  esac
}

out_dir="${TMPDIR:-/tmp}"
out_dir="${out_dir%/}/rapp-view"
mkdir -p "$out_dir"
for src in "$@"; do
  [ -f "$src" ] || { echo "shrink-image: not a file: $src" >&2; exit 1; }
  abs="$(cd "$(dirname "$src")" && pwd)/$(basename "$src")"
  size="$(dims "$abs")"
  w="${size% *}" h="${size#* }"
  case "$w$h" in '' | *[!0-9]*) echo "shrink-image: cannot read size: $src" >&2; exit 1 ;; esac
  if [ "$w" -le "$max" ] && [ "$h" -le "$max" ]; then
    echo "$abs"
    continue
  fi
  # Same file name in different folders must not collide: prefix with a checksum of the full path.
  base="$(basename "$abs")"
  out="$out_dir/$(printf '%s' "$abs" | cksum | cut -d' ' -f1)-${base%.*}.png"
  shrink "$abs" "$out"
  echo "$out"
done
