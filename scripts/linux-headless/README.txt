rApp（无界面 Linux ARM64）

用三步：

1. 装：sudo ./install.sh
   服务用运行 sudo 的那个账号跑（不用 root）；换账号加 --user <账号>。
   开机自动起，以后发了新版本自己升级。
2. 设密码：rapp password set
   和 Mac 不在同一个网里时，再设中继：rapp relay set <地址:端口> <key>（和 Mac 上 rApp「中继」里的一样）。
3. 拿连接串：rapp connect
   把打出来的那串贴到 Mac 上 rApp 的「添加设备」。它等同于密码，只发给自己。

rapp 命令要用装的那个账号运行，不要加 sudo。
终端开在 tmux 里：ssh 上来以后 tmux ls 能看到，tmux attach -t <名字> 能一起看。
升级：自动；也可以 rapp update。代理：rapp update proxy <地址>。
删掉：sudo ./uninstall.sh（数据目录 ~/rapp 留着）。
