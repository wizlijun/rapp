#!/usr/bin/env python3
"""rec.py OUT -- CMD...: run CMD in a pty, pass everything through, and keep what CMD wrote: OUT.bin (the bytes) and
OUT.reads (the byte count of each read), the format of rust/term/testdata/ps. The window size follows the outer one."""
import fcntl
import os
import pty
import select
import signal
import sys
import termios
import tty

out, argv = sys.argv[1], sys.argv[sys.argv.index("--") + 1:]
pid, fd = pty.fork()
if pid == 0:
    os.execvp(argv[0], argv)


def resize(*_):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, fcntl.ioctl(0, termios.TIOCGWINSZ, b"\0" * 8))


resize()
signal.signal(signal.SIGWINCH, resize)
saved = termios.tcgetattr(0)
tty.setraw(0)
reads = []
try:
    with open(out + ".bin", "wb") as f:
        while True:
            ready, _, _ = select.select([0, fd], [], [])
            if 0 in ready:
                os.write(fd, os.read(0, 65536))
            if fd in ready:
                try:
                    b = os.read(fd, 65536)
                except OSError:
                    break
                if not b:
                    break
                f.write(b)
                f.flush()
                reads.append(len(b))
                os.write(1, b)
finally:
    termios.tcsetattr(0, termios.TCSADRAIN, saved)
    with open(out + ".reads", "w") as f:
        f.write("\n".join(map(str, reads)) + "\n")
