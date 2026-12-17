#!/usr/bin/env python3
"""画布「在干活」刷新脚本的测试：用假的 rapp 喂列表，不碰真的中心服务、终端和画布。跑法：python3 scripts/test-canvas-live.py"""
import json, os, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
FAKE = '''#!/usr/bin/env python3
import json, os, sys
d, a = os.environ["FAKE"], sys.argv[1:]
def load(n): return json.load(open(os.path.join(d, n + ".json"), encoding="utf-8"))
def say(v, code=0): print(json.dumps(v, ensure_ascii=False)); sys.exit(code)
open(os.path.join(d, "calls"), "a").write(" ".join(a[:2]) + chr(10))
if a[0] == "load": say({"ok": True, "devices": [{"id": "1", "name": "书房", "local": True}]})
if a[:2] == ["ctx", "ls"]: say({"ok": True, "repo": "https://github.com/wizlijun/rapp.git"})
if a[:2] == ["term", "ls"]:
    v = load("ls").get(a[2] if a[2] != "--json" else "1")
    if not v["ok"]: print(v["message"])
    say(v, 0 if v["ok"] else 3)
if a[:2] == ["term", "read"]: print(load("screens").get(a[2], "")); sys.exit(0)
p = os.path.join(d, "records")
old = [json.loads(l) for l in open(p, encoding="utf-8")] if os.path.exists(p) else []
if a[:2] == ["gather", "ls"]:
    if os.environ.get("FAKE_DOWN"): print("中心服务连不上"); sys.exit(1)
    [print(json.dumps(r, ensure_ascii=False)) for r in reversed(old)]; sys.exit(0)
if a[:2] == ["gather", "add"]:
    with open(p, "a", encoding="utf-8") as f:
        for i, l in enumerate(sys.stdin): f.write(json.dumps({**json.loads(l), "seq": len(old) + i + 1}, ensure_ascii=False) + chr(10))
    say({"ok": True})
sys.exit(9)
'''


def term(i, name, cwd, state, host=False, by=None, msg=""):
    t = {"id": i, "name": name, "cwd": cwd, "fg": "claude", "ps": {"app": "claude-code", "state": state, "seq": 1, "since": 100, "msg": msg}}
    if host:
        t["host_agent"] = True
    if by:
        t["by"] = by
    return t


LS = {
    "1": {"ok": True, "device": "1", "terms": [
        term("h1", "森·太一", "/Users/b/rapp/agent/1", "done", host=True),
        term("a", "SF-261213-31", "/Users/b/nowhere/git/rapp", "working", by={"dev": "1", "name": "森·太一", "term": "h1"}),
        term("r", "zsh-3", "/Users/b/nowhere/git/rapp", "working", msg="Using Release Monitoring Skill"),
        term("n", "zsh-2", "/Users/b/nowhere/git/note.md", "idle"),
        term("g", "zsh-9", "/Users/b/nowhere/git/rapp-llm", "working")]},
    "2": {"ok": True, "device": "2", "terms": [
        term("h2", "老布", "C:\\Users\\b\\rapp\\agent\\2", "idle", host=True),
        term("w", "win-canvas", "D:\\git\\rapp\\.worktrees\\x", "blocked", by={"dev": "2", "name": "老布", "term": "h2"}, msg="画布 验收"),
        term("d", "诊断", "C:\\Users\\b\\rapp\\diag\\1", "working")]},
    "3": {"ok": False, "error": "failed", "message": "3：还没在 rApp 里登录过那台设备；点开它，输一次它的设备密码（不是开机密码），再试"},
    "4": {"ok": False, "error": "offline", "message": "4：连不上，什么都没做"},
}
SCREENS = {"a": "终端 终端 Ghostty\ngui/lib/term/x.dart", "r": "终端 画布 总览 gui/lib/term/a.dart\n门禁 发版 release TestFlight", "2/w": "画布"}


def main():
    with tempfile.TemporaryDirectory() as d:
        os.makedirs(f"{d}/bin")
        with open(f"{d}/bin/rapp", "w", encoding="utf-8") as f:
            f.write(FAKE)
        os.chmod(f"{d}/bin/rapp", 0o755)

        def put(name, v):
            with open(f"{d}/{name}.json", "w", encoding="utf-8") as f:
                json.dump(v, f, ensure_ascii=False)

        names = {"1": "书房", "2": "客厅", "3": "WinMan", "4": "手机", "7": "test-a", "8": "test-a", "9": "test-a"}
        put("device-names", {"names": {k: {"name": v} for k, v in names.items()}})
        put("ls", LS)
        put("screens", SCREENS)
        canvas, env = f"{d}/t.canvas", {**os.environ, "PATH": f"{d}/bin:" + os.environ["PATH"], "FAKE": d, "RAPP_LOCAL": d, "TMPDIR": d}

        def go(*more, **extra):
            p = subprocess.run([sys.executable, f"{HERE}/canvas-live-sessions.py", "--canvas", canvas, *more], env={**env, **extra}, capture_output=True, text=True)
            return p.returncode, p.stdout, p.stderr

        code, out, err = go("--dry-run")
        assert code == 0 and not os.path.exists(canvas) and not os.path.exists(f"{d}/records"), err

        code, out, err = go()
        assert code == 0, err
        got = json.loads(out)
        for s in got["sessions"]:
            print(f'{s["lane"]} | {s["title"]} | {s["state"]} | 认作 rapp：{s["rapp"]}')
        by = {s["session"]: s for s in got["sessions"]}
        assert set(by) == {"1/h1", "1/a", "1/r", "2/h2", "2/w"}, set(by)
        assert by["1/r"]["lane"] == "发版与官网" and by["1/a"]["lane"] == "终端" and by["2/w"]["lane"] == "画布"
        assert by["1/h1"]["lane"] == by["2/h2"]["lane"] == "Host 与命令行"
        assert by["1/a"]["title"].startswith("书房 · 森·太一 派的：") and by["2/w"]["title"].startswith("客厅 · 老布 派的：")
        assert by["1/r"]["title"] == "书房：zsh-3"
        with open(canvas, encoding="utf-8") as f:
            nodes = json.load(f)["nodes"]
        labels, texts = [n["label"] for n in nodes if n["type"] == "group"], [n["text"] for n in nodes if n["type"] == "text"]
        print("泳道：", labels)
        print("底部：", texts)
        assert labels == ["终端", "Host 与命令行", "画布", "发版与官网"]
        assert "另有 3 个别的项目的会话没显示" in texts and "读不到：WinMan（要先登录）；手机（不在线）" in texts

        # 没变：不推，不写。
        size, stamp = os.path.getsize(f"{d}/records"), os.stat(canvas).st_mtime_ns
        code, out, err = go()
        assert code == 0 and json.loads(out)["push"] == 0 and json.loads(out)["canvas"] == "没变", out
        assert (size, stamp) == (os.path.getsize(f"{d}/records"), os.stat(canvas).st_mtime_ns)
        print("没变：不推记录，不写画布")

        # 停了一个：推 gone，只推一次；那台后来能登录了：会话自己上图，底部不再写它。
        ls = json.loads(json.dumps(LS))
        ls["1"]["terms"].pop(1)
        ls["3"] = {"ok": True, "device": "3", "terms": [term("z", "SF-261213-40", "D:\\git\\rapp", "idle")]}
        put("ls", ls)
        code, out, err = go()
        got = json.loads(out)
        assert sorted(got["gone"]) == ["live-1-a-term", "today-1-a"] and "WinMan：SF-261213-40" in [s["title"] for s in got["sessions"]], got
        assert "读不到：手机（不在线）" in got["notes"], got["notes"]
        assert json.loads(go()[1])["gone"] == []
        print("停了的去掉；能登录以后不用改脚本就读到")

        # 终端名里有 U+2028、U+0085、0x1C：Python 的 splitlines 把它们也当换行，JSON 不能被切断，那台不算不在线。
        for sep in map(chr, (0x2028, 0x85, 0x1C)):
            ls["4"] = {"ok": True, "device": "4", "terms": [term("h4", f"高桥健二{sep}gaoq", "/Users/b/rapp/agent/4", "idle", host=True)]}
            put("ls", ls)
            code, out, err = go("--dry-run")
            assert code == 0, err
            got = json.loads(out)
            assert "4/h4" in [s["session"] for s in got["sessions"]] and "不在线" not in "".join(got["notes"]), (hex(ord(sep)), got["notes"])
        print("终端名带 U+2028、U+0085、0x1C 也读得到，不算不在线")

        # 中心读不到、这台读不到：只打一行，什么都不动。
        size, stamp = os.path.getsize(f"{d}/records"), os.stat(canvas).st_mtime_ns
        put("ls", LS)
        for extra in ({"FAKE_DOWN": "1"}, {}):
            if not extra:
                put("ls", {**LS, "1": {"ok": False, "message": "服务没开"}})
            code, out, err = go(**extra)
            assert code == 1 and out == "" and len(err.strip().splitlines()) == 1, (code, out, err)
            print("出错：", err.strip())
        assert (size, stamp) == (os.path.getsize(f"{d}/records"), os.stat(canvas).st_mtime_ns)
    print("都过了")


if __name__ == "__main__":
    main()
