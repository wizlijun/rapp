#!/bin/sh
# Installs rApp on the JetKVM (rapp-edge design §3.4): the programs into /userdata/rapp/, the boot hook into
# /userdata/init.d/S95rapp, then starts it. Run it from the unpacked package. Run it again from a newer package to
# upgrade: /userdata/rapp/data/ and log/ stay, and so do the terminals. Nothing outside /userdata is touched.
set -e
here=$(cd "$(dirname "$0")" && pwd)
R=/userdata/rapp
[ -d /userdata ] || { echo "这台机器上没有 /userdata：这个包是给 JetKVM 的"; exit 1; }
"$here/rapp-service" --version >/dev/null 2>&1 || { echo "rapp-service 在这台机器上跑不起来（不是 ARMv7？）"; exit 1; }
[ -x /userdata/init.d/S95rapp ] && /userdata/init.d/S95rapp stop || true
mkdir -p "$R/data" "$R/log" /userdata/init.d
for f in rapp-service rapp-term rapp-cli tmux rapp rapp-keep S95rapp uninstall.sh smoke.sh README.txt BUILD-INFO.json LICENSE; do
    cp "$here/$f" "$R/.$f.new"
    mv -f "$R/.$f.new" "$R/$f"
done
rm -rf "$R/share" "$R/licenses"
cp -R "$here/share" "$here/licenses" "$R/"
chmod 0755 "$R/rapp-service" "$R/rapp-term" "$R/rapp-cli" "$R/tmux" "$R/rapp" "$R/rapp-keep" "$R/S95rapp" "$R/uninstall.sh" "$R/smoke.sh"
cp "$R/S95rapp" /userdata/init.d/.S95rapp.new
mv -f /userdata/init.d/.S95rapp.new /userdata/init.d/S95rapp
chmod 0755 /userdata/init.d/S95rapp
/userdata/init.d/S95rapp start
echo
echo "装好了：$("$R/rapp-service" --version)"
echo "下一步（第一次装才要）："
echo "  export PATH=$R:\$PATH"
echo "  rapp password set"
echo "  rapp relay set <中继地址:端口> <key>"
echo "  rapp connect        把打出来的那串贴到 Mac 的「添加设备」"
