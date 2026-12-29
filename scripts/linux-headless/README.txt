rApp (Linux ARM64, no screen)

Three steps:

1. Install: sudo ./install.sh
   The service runs as the account that ran sudo (never as root). To pick another account, add --user <account>.
   It starts when the machine boots and updates itself when a new version comes out.
2. Set the password: rapp password set
   If the Mac is on another network, also set the relay: rapp relay set <host:port> <key> (the same as in "Relay" in rApp on the Mac).
3. Get the connect string: rapp connect
   Paste what it prints into "Add device" in rApp on the Mac. It works like a password: send it only to yourself.

Run rapp as the account it was installed for, without sudo.
Terminals open in tmux, in a server of their own: after you ssh in, tmux -L rapp ls lists them and tmux -L rapp attach -t rapp-<terminal name> lets you watch along (Ctrl-b d leaves without closing it).
Updates: automatic; or run rapp update. Proxy: rapp update proxy <address>.
Remove: sudo ./uninstall.sh (the data folder ~/rapp stays).

--------------------------------------------------------------------------------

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
终端开在 tmux 里，用的是 rApp 自己的 tmux 服务：ssh 上来以后 tmux -L rapp ls 能看到，tmux -L rapp attach -t rapp-<终端名> 能一起看（按 Ctrl-b d 退出，终端不关）。
升级：自动；也可以 rapp update。代理：rapp update proxy <地址>。
删掉：sudo ./uninstall.sh（数据目录 ~/rapp 留着）。

--------------------------------------------------------------------------------

rApp（画面なし Linux ARM64）

3 ステップで使えます:

1. インストール: sudo ./install.sh
   サービスは sudo を実行したアカウントで動きます（root では動きません）。別のアカウントにするには --user <アカウント> を付けます。
   マシンの起動時に自動で立ち上がり、新しいバージョンが出たら自分でアップデートします。
2. パスワードを設定: rapp password set
   Mac と別のネットワークにあるときは、中継サーバーも設定します: rapp relay set <アドレス:ポート> <key>（Mac の rApp の「中継サーバー」と同じもの）。
3. 接続文字列を取得: rapp connect
   表示された文字列を Mac の rApp の「デバイスを追加」に貼り付けます。パスワードと同じなので、自分にだけ送ってください。

rapp コマンドはインストールしたアカウントで、sudo を付けずに実行します。
ターミナルは rApp 専用の tmux サーバーの中で開きます: ssh でログインしたあと tmux -L rapp ls で一覧が見え、tmux -L rapp attach -t rapp-<ターミナル名> で一緒に見られます（Ctrl-b d で抜けてもターミナルは閉じません）。
アップデート: 自動。rapp update でも手動でできます。プロキシ: rapp update proxy <アドレス>。
削除: sudo ./uninstall.sh（データフォルダー ~/rapp は残ります）。
