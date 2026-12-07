#!/usr/bin/env python3
"""Sets up rApp for a second macOS account from the main one, before that account has ever opened rApp.

  sudo /usr/bin/python3 -I provision.py setup  <account>   write its ID, device password, port, LaunchAgent
  sudo /usr/bin/python3 -I provision.py show   <account>   its ID and device password, and whether its service runs
  sudo /usr/bin/python3 -I provision.py undo   <account>   stop it, remove the LaunchAgent, move its data root aside

No relay and no key: the first login is over the LAN with ID@IP and the device password; the account's user sets their
own relay and key afterwards. A probe, not the product: see README.md. Every file in the other account is written as that account, never as root.
"""
import argparse
import datetime
import json
import os
import plistlib
import pwd
import re
import secrets
import socket
import subprocess
import sys

APP = "/Applications/rapp.app"
LABEL = "com.rapp.service"
SERVICE = APP + "/Contents/MacOS/rapp-service"
PW_CHARS = "abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789"  # rapp_net::crypto::random_password


def die(msg):
    sys.exit("停下了：" + msg)


def data_root(home):
    """The account's data root: the pointer file's path, else ~/rapp (rapp_net::config::home_from)."""
    try:
        with open(os.path.join(home, "Library/Application Support/rapp/data-root")) as f:
            line = f.readline().strip()
        if line.startswith("/"):
            return line
    except FileNotFoundError:
        pass
    return os.path.join(home, "rapp")


def as_account(user, fn):
    """Runs fn in a child that has become `user` for good; returns its JSON-able result. user None: run as is (tests)."""
    r, w = os.pipe()
    pid = os.fork()
    if pid == 0:
        code = 1
        try:
            os.close(r)
            os.chdir("/")
            if user is not None:
                os.initgroups(user.pw_name, user.pw_gid)
                os.setgid(user.pw_gid)
                os.setuid(user.pw_uid)
            os.umask(0o077)
            out = {"ok": fn()}
            code = 0
        except BaseException as e:  # reported by the parent
            out = {"err": "%s: %s" % (type(e).__name__, e)}
        with os.fdopen(w, "w") as f:
            json.dump(out, f)
        os._exit(code)
    os.close(w)
    with os.fdopen(r) as f:
        text = f.read()
    os.waitpid(pid, 0)
    out = json.loads(text) if text else {"err": "子进程没有回话"}
    if "err" in out:
        die(out["err"])
    return out["ok"]


def free_ports():
    """The first pair of rApp ports nobody holds (rust/service/src/ports.rs: 22028/22029, then up by 2)."""
    for k in range(1, 16):  # the first pair is the main account's
        port, ipc = 22028 + 2 * k, 22029 + 2 * k
        try:
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as u, socket.socket() as t:
                u.bind(("0.0.0.0", port))
                t.bind(("127.0.0.1", ipc))
            return {"port": port, "ipc_port": ipc}
        except OSError:
            continue
    die("22030–22059 都被占用")


def lan_ips():
    """This Mac's private IPv4 addresses (no loopback, no proxy TUN)."""
    out = subprocess.run(["/sbin/ifconfig"], capture_output=True, text=True).stdout
    ips = re.findall(r"^\tinet (\d+\.\d+\.\d+\.\d+) ", out, re.M)
    return [ip for ip in ips if re.match(r"10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.", ip)]


def plan(main_root, account):
    """What the new account gets. Nothing secret comes from the main account, only its device name."""
    with open(os.path.join(main_root, "local/service.json")) as f:
        main_name = json.load(f)["name"]
    service = {
        "id": str(100_000_000 + secrets.randbelow(900_000_000)),
        "name": "%s-%s" % (main_name, account),
        "password": "".join(secrets.choice(PW_CHARS) for _ in range(8)),
    }
    return service, free_ports()


def print_login(s):
    print("  设备名    %s\n  设备密码  %s" % (s["name"], s["password"]))
    if not s["ports"]:
        print("  ID        %s（服务还没启动过，端口未知）" % s["id"])
        return
    for i, ip in enumerate(lan_ips()):
        print("  %s%s@%s:%d" % ("局域网    " if i == 0 else "          ", s["id"], ip, s["ports"]["port"]))
    print("  本机      %s@127.0.0.1:%d   （在主账号的 rApp 里添加用这个）" % (s["id"], s["ports"]["port"]))


def write_new(path, data, mode=0o600):
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, mode)
    with os.fdopen(fd, "wb") as f:
        f.write(data)


def setup_files(home, service, ports):
    root = data_root(home)
    local = os.path.join(root, "local")
    plist = os.path.join(home, "Library/LaunchAgents", LABEL + ".plist")
    old = os.path.join(home, "Library/Application Support/rapp/service.json")
    for p in (root, plist, old):
        if os.path.lexists(p):
            raise RuntimeError("这个账户已经有 rApp 的东西了，没有改动：" + p)
    logs = os.path.join(home, "Library/Logs/rapp")
    os.makedirs(local, 0o700)
    os.makedirs(logs, 0o700, exist_ok=True)
    os.makedirs(os.path.dirname(plist), 0o700, exist_ok=True)
    # Tried first by the service, so the address printed now is the one it will have.
    write_new(os.path.join(local, "ports.json"), json.dumps(ports).encode())
    write_new(os.path.join(local, "service.json"), json.dumps(service, ensure_ascii=False, indent=2).encode())
    # The same agent scripts/pkg/postinstall and the GUI write.
    log = os.path.join(logs, "launchd.log")
    write_new(plist, plistlib.dumps({"Label": LABEL, "ProgramArguments": [SERVICE], "StandardOutPath": log,
                                     "StandardErrorPath": log, "RunAtLoad": True, "KeepAlive": True}), 0o644)
    return root


def read_service(home):
    local = os.path.join(data_root(home), "local")
    with open(os.path.join(local, "service.json")) as f:
        s = json.load(f)
    try:
        with open(os.path.join(local, "ports.json")) as f:
            ports = json.load(f)
    except FileNotFoundError:
        ports = None
    return {"id": s.get("id"), "name": s.get("name"), "password": s.get("password"), "ports": ports}


def connect_string(home):
    """What `rapp connect` says in that account; None from an rApp without it."""
    env = {"HOME": home, "PATH": "/usr/bin:/bin"}
    r = subprocess.run([APP + "/Contents/MacOS/rapp-cli", "connect"], env=env, capture_output=True, text=True)
    return r.stdout.strip() if r.returncode == 0 else None


def undo_files(home):
    root = data_root(home)
    plist = os.path.join(home, "Library/LaunchAgents", LABEL + ".plist")
    if os.path.lexists(plist):
        os.unlink(plist)
    if not os.path.lexists(root):
        return None
    aside = root + "-removed-" + datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    os.rename(root, aside)
    return aside


def launchctl(*args):
    return subprocess.run(["/bin/launchctl", *args], capture_output=True, text=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("action", choices=["setup", "show", "undo"])
    ap.add_argument("account")
    ap.add_argument("--test-main-root", help=argparse.SUPPRESS)
    ap.add_argument("--test-home", help=argparse.SUPPRESS)
    a = ap.parse_args()
    test = a.test_home is not None
    if test:
        if os.geteuid() == 0:
            die("测试参数不能用 root 跑")
        user, home, main_root, gui = None, a.test_home, a.test_main_root, None
    else:
        if os.geteuid() != 0:
            die("请在前面加 sudo")
        who = os.environ.get("SUDO_USER")
        if not who or who == "root":
            die("请从主账号用 sudo 运行，不要直接用 root")
        try:
            user = pwd.getpwnam(a.account)
        except KeyError:
            die("没有这个账户：" + a.account)
        if user.pw_uid < 501 or user.pw_name == who:
            die("要写另一个普通账户的名字")
        home, main_root = user.pw_dir, data_root(pwd.getpwnam(who).pw_dir)
        gui = "gui/%d" % user.pw_uid
    logged_in = gui is not None and launchctl("print", gui).returncode == 0

    if a.action == "setup":
        if not os.path.exists(SERVICE):
            die("没有找到 " + SERVICE)
        service, ports = plan(main_root, a.account)
        as_account(user, lambda: setup_files(home, service, ports))
        print("写好了。")
        print_login(dict(service, ports=ports))
        if logged_in:
            r = launchctl("bootstrap", gui, os.path.join(home, "Library/LaunchAgents", LABEL + ".plist"))
            print("  这个账户已登录，服务" + ("已启动" if r.returncode == 0 else "没启动：" + r.stderr.strip()))
        else:
            print("  这个账户还没登录桌面；登录以后服务会自己启动")
    elif a.action == "show":
        s = as_account(user, lambda: read_service(home))
        running = gui is not None and "state = running" in launchctl("print", gui + "/" + LABEL).stdout
        print_login(s)
        print("  桌面      " + ("已登录" if logged_in else "没登录"))
        print("  服务      " + ("在运行" if running else "没运行"))
        text = as_account(user, lambda: connect_string(home)) if running else None
        if text:
            print("\n连接串（等同于密码，只发给本人；对方在「添加设备」里粘贴）：\n" + text)
    else:
        if gui is not None:
            launchctl("bootout", gui + "/" + LABEL)
        aside = as_account(user, lambda: undo_files(home))
        print("撤掉了。" + ("原来的数据挪到 " + aside if aside else "没有数据目录"))


if __name__ == "__main__":
    main()
