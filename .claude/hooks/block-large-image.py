#!/usr/bin/env python3
"""PreToolUse hook for Read: refuse an image with a side over 2000 px.

Once a session holds many images, the API rejects every request if any image has a side over 2000 px,
and the image stays in the history, so the session keeps failing (CLAUDE.md, "图片"). Exit 2 blocks the
Read and hands stderr to the model. Anything this script cannot judge is let through (exit 0).
"""
import json
import os
import struct
import sys

LIMIT = 2000
EXTS = (".png", ".jpg", ".jpeg", ".gif", ".webp")


def size(path):
    """(width, height) of a PNG, GIF, JPEG or WebP file, or None."""
    with open(path, "rb") as f:
        head = f.read(32)
        if head[:8] == b"\x89PNG\r\n\x1a\n":
            return struct.unpack(">II", head[16:24])
        if head[:6] in (b"GIF87a", b"GIF89a"):
            return struct.unpack("<HH", head[6:10])
        if head[:4] == b"RIFF" and head[8:12] == b"WEBP":
            kind = head[12:16]
            if kind == b"VP8X":
                return (1 + int.from_bytes(head[24:27], "little"), 1 + int.from_bytes(head[27:30], "little"))
            if kind == b"VP8L":
                bits = int.from_bytes(head[21:25], "little")
                return (1 + (bits & 0x3FFF), 1 + ((bits >> 14) & 0x3FFF))
            if kind == b"VP8 ":
                w, h = struct.unpack("<HH", head[26:30])
                return (w & 0x3FFF, h & 0x3FFF)
            return None
        if head[:2] == b"\xff\xd8":
            f.seek(2)
            while True:
                byte = f.read(1)
                if not byte:
                    return None
                if byte != b"\xff":
                    continue
                marker = f.read(1)
                while marker == b"\xff":
                    marker = f.read(1)
                if not marker:
                    return None
                m = marker[0]
                if m in (0x00, 0x01) or 0xD0 <= m <= 0xD9:
                    continue
                seg = f.read(2)
                if len(seg) < 2:
                    return None
                length = struct.unpack(">H", seg)[0]
                if 0xC0 <= m <= 0xCF and m not in (0xC4, 0xC8, 0xCC):
                    body = f.read(5)
                    h, w = struct.unpack(">HH", body[1:5])
                    return (w, h)
                f.seek(length - 2, os.SEEK_CUR)
    return None


def main():
    event = json.load(sys.stdin)
    path = (event.get("tool_input") or {}).get("file_path") or ""
    if not path.lower().endswith(EXTS):
        return 0
    if not os.path.isabs(path):
        path = os.path.join(event.get("cwd") or os.getcwd(), path)
    dims = size(path)
    if not dims or max(dims) <= LIMIT:
        return 0
    sys.stderr.write(
        "没有读取：%s 是 %d×%d，有一边超过 %d 像素。这样的图读进会话，图片一多之后每次请求都会报 400。\n"
        "改为：派子 agent 去看图，只收文字结论；或者先跑 scripts/shrink-image.sh \"%s\"，再读它打印出来的路径。\n"
        "效果图是给用户看的，不需要自己读。见 CLAUDE.md「图片」一节。\n" % (path, dims[0], dims[1], LIMIT, path)
    )
    return 2


if __name__ == "__main__":
    try:
        code = main()
    except Exception:
        code = 0
    sys.exit(code)
