#!/bin/sh
# Takes rApp off the JetKVM (rapp-edge design §3.4): stops it, removes the boot hook and the programs. The data
# (/userdata/rapp/data/: this device's identity, password and devices) and the log stay, and so do the terminals still
# running in tmux, with the tmux program to reach them. --purge removes all of it, the terminals too.
R=/userdata/rapp
[ -x /userdata/init.d/S95rapp ] && /userdata/init.d/S95rapp stop
rm -f /userdata/init.d/S95rapp
cd "$R" 2>/dev/null || exit 0
rm -rf rapp-service rapp-term rapp-cli rapp rapp-keep S95rapp smoke.sh README.txt BUILD-INFO.json LICENSE run home
if [ "$1" = --purge ]; then
    [ -x "$R/tmux" ] && "$R/tmux" kill-server 2>/dev/null
    cd / && rm -rf "$R"
    echo "rApp 已删除：程序、数据、日志和终端都没了"
else
    rm -f uninstall.sh
    echo "rApp 已删除。留着的：数据 $R/data、日志 $R/log、tmux 和还开着的终端"
    echo "  看终端：$R/tmux ls；全结束：$R/tmux kill-server；什么都不留：rm -rf $R"
fi
