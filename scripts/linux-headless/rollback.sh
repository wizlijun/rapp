#!/bin/sh
# Put the previous rApp version back (headless design §5): swap the current and previous links of the install root
# ($1, /opt/rapp) and write the version that would not start into rolled-back, so the service never installs it by
# itself again. Exit 1 when there is nothing to go back to (first install, or already gone back once to this one):
# rapp.service then stays failed.
set -u
root=${1:-/opt/rapp}
cur=$(readlink "$root/current" 2>/dev/null || true)
prev=$(readlink "$root/previous" 2>/dev/null || true)
if [ -z "$cur" ] || [ -z "$prev" ] || [ "$cur" = "$prev" ] || [ ! -x "$root/$prev/rapp-service" ]; then
    echo "rapp-rollback: 没有上一版可以回去，rapp.service 留在失败状态" >&2
    exit 1
fi
# The version we would go back to is the one we already left because it failed: do not swing back and forth.
if [ "$(cat "$root/rolled-back" 2>/dev/null)" = "$prev" ]; then
    echo "rapp-rollback: $prev 已经退回过一次，不再来回切；rapp.service 留在失败状态" >&2
    exit 1
fi
ln -sfn "$cur" "$root/.previous.new" && mv -Tf "$root/.previous.new" "$root/previous" || exit 1
ln -sfn "$prev" "$root/.current.new" && mv -Tf "$root/.current.new" "$root/current" || exit 1
printf '%s\n' "$cur" > "$root/rolled-back.new" && mv -f "$root/rolled-back.new" "$root/rolled-back" || exit 1
echo "rapp-rollback: $cur 起不来，已回到 $prev"
