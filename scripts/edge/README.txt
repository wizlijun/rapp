rApp for the JetKVM (ARMv7, no screen)
======================================

What it is: a small rApp device. Your other rApp devices reach it through your relay, open terminals on it, and borrow
its ports (80 for the KVM page, 22 for SSH).

Install (as root, on the JetKVM):
  tar -xzf rapp-<version>-linux-armv7-edge.tar.gz -C /userdata
  sh /userdata/rapp-<version>-linux-armv7-edge/install.sh
  export PATH=/userdata/rapp:$PATH
  rapp password set
  rapp relay set <relay-host:port> <key>
  rapp connect          then paste what it prints into "Add device" on the Mac

Where things are:
  /userdata/rapp/              the programs
  /userdata/rapp/data/         this device's identity, password, paired devices, shares
  /userdata/rapp/log/          keep.log, service.out, service.log (1 MB each, a few old ones kept)
  /userdata/init.d/S95rapp     starts it at boot: S95rapp start|stop|restart|status

Stop leaves the terminals running (they live in tmux: /userdata/rapp/tmux ls).
Remove: sh /userdata/rapp/uninstall.sh  (--purge also removes the data and the terminals)

rApp（JetKVM 版）
- 装：tar -xzf … -C /userdata，再 sh /userdata/rapp-<版本>-linux-armv7-edge/install.sh
- 第一次：rapp password set，rapp relay set <中继地址:端口> <key>，rapp connect，把那串贴到 Mac 的「添加设备」
- 停：/userdata/init.d/S95rapp stop（终端不停）；删：sh /userdata/rapp/uninstall.sh
