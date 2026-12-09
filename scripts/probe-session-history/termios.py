#!/usr/bin/env python3
"""探查 P7（会话历史规格 §7.3）：从 pty 主端看 ECHO 和 ICANON，判断是不是在输密码。

用法：termios.py [--keys 文字]… [--secs 秒] -- 命令…

- 开一个 120x32 的 pty 跑命令，每 100 毫秒从主端 tcgetattr。ECHO 或 ICANON 变了就打印一行。
- --keys 可以写几次，每次在屏幕安静 1 秒以后送一段；认 \\r \\n \\t \\e \\xNN。只用来敲命令，不要用来送密码。
- 到时间先打印结束时的样子，再送 2 次 Ctrl-C，然后断开 pty、结束命令。
- 「判成密码」＝ ECHO 关而且 ICANON 开。
- 「末行」是最后一个换行以后的输出，去掉了转义序列。全屏程序移动光标，这一栏对它不作数。
"""
import os
import sys

# 本文件和标准库的 termios 同名，别让 import 找到自己。只去掉本文件所在的目录：python3 -I 时 sys.path 里没有它。
HERE = os.path.dirname(os.path.realpath(__file__))
sys.path[:] = [p for p in sys.path if os.path.realpath(p or ".") != HERE]

import argparse
import fcntl
import pty
import re
import select
import signal
import struct
import termios
import time

ESC = re.compile(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[P_^][^\x1b]*\x1b\\|\x1b\[[0-?]*[ -/]*[@-~]|\x1b[ -/]*[0-~]")


def last_line(raw):
    text = ESC.sub("", raw.decode("utf-8", "replace"))
    line = []
    col = 0
    for ch in text.replace("\r\n", "\n").rsplit("\n", 1)[-1]:
        if ch == "\r":
            col = 0
        elif ch == "\b":
            col = max(0, col - 1)
        elif ch >= " ":
            line[col:col + 1] = [ch]
            col += 1
    return "".join(line)


def unescape(s):
    table = {"r": "\r", "n": "\n", "t": "\t", "e": "\x1b", "\\": "\\"}

    def one(m):
        g = m.group(1)
        return chr(int(g[1:], 16)) if g[0] == "x" else table[g]

    return re.sub(r"\\(x[0-9a-fA-F]{2}|[rnte\\])", one, s).encode()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--keys", action="append", default=[])
    ap.add_argument("--secs", type=float, default=4)
    ap.add_argument("cmd", nargs=argparse.REMAINDER)
    a = ap.parse_args()
    cmd = a.cmd[1:] if a.cmd[:1] == ["--"] else a.cmd
    if not cmd:
        ap.error("没有命令")

    pid, fd = pty.fork()
    if pid == 0:
        os.environ["TERM"] = "xterm-256color"
        try:
            os.execvp(cmd[0], cmd)
        except OSError as e:
            print(e, file=sys.stderr)
            os._exit(127)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 32, 120, 0, 0))

    start = last_out = time.monotonic()
    raw = b""
    seen = None
    keys = [unescape(k) for k in a.keys]

    def show(tag, now):
        echo, canon = seen
        print("%6d ms  %s  ECHO %s  ICANON %s  判成密码 %s  末行 %r" % (
            (now - start) * 1000, tag, "开" if echo else "关", "开" if canon else "关",
            "是" if canon and not echo else "否", last_line(raw)[-160:]), flush=True)

    open_ = True
    try:
        while open_ and time.monotonic() - start < a.secs:
            tick = time.monotonic() + 0.1
            while time.monotonic() < tick:
                if select.select([fd], [], [], max(0, tick - time.monotonic()))[0]:
                    try:
                        got = os.read(fd, 65536)
                    except OSError:
                        got = b""
                    if not got:
                        open_ = False
                        break
                    raw = (raw + got)[-65536:]
                    last_out = time.monotonic()
            if not open_:
                break
            flags = termios.tcgetattr(fd)[3]
            now = time.monotonic()
            state = (bool(flags & termios.ECHO), bool(flags & termios.ICANON))
            if state != seen:
                seen = state
                show("变了", now)
            if keys and now - last_out > 1 and now - start > 1:
                try:
                    os.write(fd, keys[0])
                except OSError:  # 命令正好退了；这一段算没送出去
                    open_ = False
                    break
                keys.pop(0)
                last_out = now
                show("送字", now)
        if open_ and seen:
            show("结束", time.monotonic())
        if keys:
            print("有 %d 段 --keys 没送出去" % len(keys))
        if not open_:
            print("命令自己结束了；最后的输出：%r" % ESC.sub("", raw.decode("utf-8", "replace"))[-300:])
        for _ in range(2 if open_ else 0):
            try:
                os.write(fd, b"\x03")
            except OSError:  # 第 1 次就退了
                break
            time.sleep(0.3)
    finally:
        try:
            os.killpg(pid, signal.SIGHUP)
        except (ProcessLookupError, PermissionError):
            pass
        os.close(fd)
        time.sleep(0.2)
        try:
            os.killpg(pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
        for _ in range(20):  # sudo 是 root 的，杀不动；它收到 Ctrl-C 会自己退
            if os.waitpid(pid, os.WNOHANG)[0]:
                break
            time.sleep(0.1)
        else:
            print("进程 %d 还没退" % pid)


if __name__ == "__main__":
    main()
