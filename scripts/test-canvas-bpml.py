#!/usr/bin/env python3
"""画布「bpml」刷新脚本的测试：假的 Host 目录（任务单、报告、RECORD、ASK）、假的 rapp（终端列表、中心服务的记录），
不碰真的中心服务、终端和画布。跑法：python3 scripts/test-canvas-bpml.py"""
import json, os, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
NOW = 1797515000  # 2026-12-17 22:43（东京）
DAY = 86400
FAKE = '''#!/usr/bin/env python3
import json, os, sys
d, a = os.environ["FAKE"], sys.argv[1:]
def load(n): return json.load(open(os.path.join(d, n + ".json"), encoding="utf-8"))
def say(v, code=0): print(json.dumps(v, ensure_ascii=False)); sys.exit(code)
if a[0] == "load": say({"ok": True, "devices": [{"id": "1", "name": "书房", "local": True}]})
if a[:2] == ["term", "ls"]:
    v = load("ls").get(a[2] if a[2] != "--json" else "1")
    if not v["ok"]: print(v["message"])
    say(v, 0 if v["ok"] else 3)
p = os.path.join(d, "records")
old = [json.loads(l) for l in open(p, encoding="utf-8")] if os.path.exists(p) else []
if a[:2] == ["gather", "ls"]:
    if os.environ.get("FAKE_DOWN"): print("中心服务连不上"); sys.exit(1)
    [print(json.dumps(r, ensure_ascii=False)) for r in reversed(old)]; sys.exit(0)
if a[:2] == ["gather", "add"]:
    if os.environ.get("RAPP_TERM"): print("推的时候带着 RAPP_TERM"); sys.exit(8)
    with open(p, "a", encoding="utf-8") as f:
        for i, l in enumerate(sys.stdin): f.write(json.dumps({**json.loads(l), "seq": len(old) + i + 1}, ensure_ascii=False) + chr(10))
    say({"ok": True})
sys.exit(9)
'''


def term(i, name, state, host=False, by=None, msg=""):
    t = {"id": i, "name": name, "cwd": "/x", "fg": "claude", "ps": {"app": "claude-code", "state": state, "seq": 1, "since": 100, "msg": msg}}
    if host:
        t["host_agent"] = True
    if by:
        t["by"] = by
    return t


SHEET = """# {title}

东家 2026-12-17：「{said}」

## 要做

1. **先读代码**：看清现在怎么做。
2. **改**：照规格改。
3. **测试**：假数据。
4. **看图**：一轮。

## 验收

- 验收：测试过 | 谁验：都验
- 验收：合并后重跑 | 谁验：都验
"""

REPORT = """# 报告

## 结果

- 做完了，合进本机 main。

## 我自己定的

- **列宽 260**：给连线的字留地方。
- 记录放个人层：报告是 Host 自己的。

## 卡在哪

- 中心服务连不上，重试了一次（网络）。
- 一开始理解错了需求，东家又说了一遍。

## 没验证的

- 没在真的 rApp 里点过。

验收（Host，12-17 22:1x）：{verdict}
"""


def main():
    with tempfile.TemporaryDirectory() as d:
        os.makedirs(f"{d}/bin")
        with open(f"{d}/bin/rapp", "w", encoding="utf-8") as f:
            f.write(FAKE)
        os.chmod(f"{d}/bin/rapp", 0o755)
        host = f"{d}/host"
        os.makedirs(f"{host}/crew")

        def put(name, v):
            with open(f"{d}/{name}.json", "w", encoding="utf-8") as f:
                json.dump(v, f, ensure_ascii=False)

        def file(path, text, at=NOW - 3600):
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
            os.utime(path, (at, at))

        # 12 件活：a 在做（小弟在干活）、b 被拦（等人点头）、c 合并了、d 交回没过、e 合了但等东家定（验收那行）、
        # f 交了报告等 Host 验、g–k 合并了、old 4 天前的（不放）。
        rec = ["# 记录", ""]
        tasks = {"a": "在做的活", "b": "被拦的活", "c": "合并了的活", "d": "没过的活", "e": "等东家的活", "f": "交了报告的活",
                 "g": "活 g", "h": "活 h", "i": "活 i", "j": "活 j", "k": "活 k", "old": "很久以前的活"}
        for n, (slug, title) in enumerate(tasks.items()):
            at = NOW - 4 * DAY if slug == "old" else NOW - 3600 * (len(tasks) - n)
            file(f"{host}/crew/{slug}-task.md", SHEET.format(title=title, said=f"{title}，做一下"), at)
            day = "12-13" if slug == "old" else "12-17"
            rec.append(f"- [接] {day} 东家：{title}。")
            rec.append(f"- [办] {day} {slug}-x 派 term:pty:{slug}T00（crew/{slug}-task.md）。")
        for slug in "cdefghijk":
            verdict = {"d": "没过：看图 1 轮没过，没合。", "e": "6 行都过。待东家定：浅色要不要也半透明。", "f": ""}.get(slug, "5 行都过。没在真机上跑过。")
            file(f"{host}/crew/{slug}-report.md", REPORT.format(verdict=verdict) if verdict else REPORT.split("验收（")[0], NOW - 1800)
        for slug in "ceghijk":
            rec.append(f"- [结] 12-17 {slug}-x 合并 {ord(slug):03x}12345a（{slug} 的提交）；term end。")
        rec.append("- [还] 12-17 d-x 交回没过验收，分支没合。")
        file(f"{host}/RECORD.md", "\n".join(rec) + "\n")
        file(f"{host}/ASK.md", "# 等你定\n\n- [ ] 2026-12-17 b 那件要不要加一条？（建议 A。报告 crew/b-report.md）\n- [x] 2026-12-17 a 的事 答复：好\n")
        file(f"{host}/PREDICT.md", "")

        ls = {"1": {"ok": True, "device": "1", "terms": [
            term("h1", "森·太一", "done", host=True),
            term("term:pty:aT00", "a-x", "working", by={"dev": "1", "term": "h1"}),
            term("term:pty:bT00", "b-x", "blocked", by={"dev": "1", "term": "h1"}, msg="等确认")]},
            "2": {"ok": True, "device": "2", "terms": [term("h2", "老布", "working", host=True, msg="在发版")]},
            "3": {"ok": False, "message": "3：连不上"}}
        put("ls", ls)
        put("device-names", {"names": {"1": {"name": "书房"}, "2": {"name": "客厅"}, "3": {"name": "手机"}}})
        canvas = f"{d}/bpml.canvas"
        # 在终端里跑时有 RAPP_TERM：推记录不能带着它（带着，本机服务给每条记上这个终端）。
        env = {**os.environ, "PATH": f"{d}/bin:" + os.environ["PATH"], "FAKE": d, "RAPP_LOCAL": d, "TMPDIR": d, "RAPP_TERM": "term:pty:me"}

        def go(*more, **extra):
            p = subprocess.run([sys.executable, f"{HERE}/canvas-bpml.py", "--canvas", canvas, "--host", host, "--now", str(NOW), *more],
                               env={**env, **extra}, capture_output=True, text=True)
            return p.returncode, p.stdout, p.stderr

        def records():
            last = {}
            for l in open(f"{d}/records", encoding="utf-8"):
                r = json.loads(l)
                last[r["id"]] = r
            return {i: r for i, r in last.items() if not r.get("gone")}

        # --dry-run：不推、不写。
        code, out, err = go("--dry-run")
        assert code == 0 and not os.path.exists(canvas) and not os.path.exists(f"{d}/records"), err
        print("--dry-run：不推记录，不写画布")

        code, out, err = go()
        assert code == 0, err
        got = json.loads(out)
        doc = json.load(open(canvas, encoding="utf-8"))
        frames = [n for n in doc["nodes"] if n.get("rapp", {}).get("role") == "frame"]
        groups = {n["id"]: n for n in doc["nodes"] if n["type"] == "group"}

        # 顶上一行：在跑的是 a、b、d 之外没结束的（a、b、f），最该看：等东家的（b、e）、没过的（d）。
        print("顶上：", groups["top"]["label"])
        assert groups["top"]["label"] == "现在 3 件在跑，最该看 3 件：被拦的活；等东家的活；没过的活", groups["top"]["label"]
        assert next(f for f in frames if f["id"] == "bpml-e")["label"] == "5. 等东家定：浅色要不要也半透明 · 等东家的活", [f["label"] for f in frames]
        # 上限 8 件，4 天前的不放，在做的先放。
        slugs = [f["id"][len("bpml-"):] for f in frames]
        print("放了：", slugs)
        assert len(frames) == 8 and "old" not in slugs and slugs[:3] == ["a", "b", "f"], slugs
        assert any("还有 3 件没放" in n for n in got["notes"]), got["notes"]
        for f in frames:
            assert f["rapp"]["template"] == "templates/bpml-flow.yaml" and f["rapp"]["source"]["gather"]["key"] == f'bpml:{f["id"][5:]}:'
            assert f["width"] == 2012 and f["height"] >= 40 + 44 + 3 * 80 + 20
        assert groups["hosts"]["label"] == "外环 · 各台的 Host（2 台）"
        hosts_text = next(n["text"] for n in doc["nodes"] if n["id"] == "hosts-text")
        assert "**老布**（客厅）：在发版" in hosts_text and "手机（不在线）" in hosts_text, hosts_text

        rs = records()
        cards = {r["key"]: r for r in rs.values() if "link" not in r}
        links = [r for r in rs.values() if "link" in r]

        def lanes(slug):
            return sorted((r["fields"]["lane"], r["fields"]["col"], r["state"]) for k, r in cards.items() if k.startswith(f"bpml:{slug}:"))

        # 流程：交代（东家）→ 任务单（Host）→ 小弟 → 验收（Host）→ 结束（Host）；任务单下面是小弟的步骤（3 张：2 步 + 还有 2 步）。
        c = lanes("c")
        for cell in [("owner", "start", "过了"), ("host", "sheet", "过了"), ("crew", "crew", "过了"), ("host", "gate", "过了"), ("host", "end", "过了")]:
            assert cell in c, (cell, c)
        assert sum(1 for x in c if x[:2] == ("crew", "sheet")) == 3 and cards["bpml:c:step-more"]["title"] == "还有 2 步"
        assert cards["bpml:c:start"]["text"].startswith("「合并了的活，做一下」") and "出处：crew/c-task.md 第 3 行" in cards["bpml:c:start"]["text"]
        assert cards["bpml:c:end"]["ref"]["commit"] == "06312345a" and cards["bpml:c:end"]["title"] == "● 合并 06312345a"
        flow = sorted((l["link"]["from"].split(":")[2], l["link"]["to"].split(":")[2], l.get("text", "")) for l in links if l["key"].startswith("bpml:c:"))
        assert flow == [("crew", "gate", "交回"), ("gate", "end", "过了"), ("sheet", "crew", "派"), ("start", "sheet", "交代")], flow
        assert all(l.get("text") for l in links), "每条线都写字，不让画布写关系名"
        # 决策（报告里「我自己定的」）、问题（三类：外部、需求理解、决策），都带出处，点开有报告。
        assert cards["bpml:c:dec-1"]["title"] == "◇ 列宽 260" and cards["bpml:c:dec-1"]["fields"]["col"] == "decide"
        kinds = [cards[f"bpml:c:issue-{i}"]["fields"]["badge"] for i in (1, 2, 3)]
        assert kinds == ["外部", "需求理解", "决策"], kinds
        assert cards["bpml:c:issue-1"]["ref"]["url"].endswith("/crew/c-report.md")
        # Host 验收时说的「没在真机上跑过」挂在 Host 道的问题列。
        assert cards["bpml:c:host-issue-1"]["fields"]["lane"] == "host" and cards["bpml:c:host-issue-1"]["state"] == "外部"
        # 在做的：小弟那张带会话，点了进终端；被拦的是「被拦」，ASK 里没答复的那条挂在东家道、连到验收。
        assert cards["bpml:a:crew"]["ref"]["session"] == "1/term:pty:aT00" and cards["bpml:a:crew"]["title"] == "小弟 a-x · 在干活"
        assert cards["bpml:b:crew"]["state"] == "被拦" and cards["bpml:b:wait-1"]["fields"]["lane"] == "owner"
        assert any(l["link"]["from"] == "bpml:b:wait-1" and l["link"]["to"] == "bpml:b:gate" and l["text"] == "等你定" for l in links)
        # 没过：验收没过、结束是「交回，没合」，小弟道上有「返工」，从验收连过去。
        assert cards["bpml:d:gate"]["state"] == "没过" and cards["bpml:d:end"]["title"] == "● 交回，没合"
        assert cards["bpml:d:redo"]["fields"]["lane"] == "crew" and any(l["link"]["to"] == "bpml:d:redo" for l in links)
        assert {cards[f"bpml:d:{k}"]["state"] for k in ("step-1", "step-2", "step-more")} == {"没过"} and "bpml:d:host-issue-1" not in cards
        assert cards["bpml:b:wait-1"]["title"].startswith("等东家定：b 那件要不要加一条")
        # 合了但等东家定：验收那行里的「待东家定」放到东家道。
        assert cards["bpml:e:wait-1"]["title"].startswith("等东家定：浅色要不要也半透明")
        # 交了报告、Host 还没验。
        assert cards["bpml:f:gate"]["state"] == "在验" and cards["bpml:f:crew"]["title"].endswith("交了报告")
        # 每张卡片都有出处（文件和行，或提交号）。
        assert all(r.get("ref") for r in rs.values()), "每条都带 ref"
        assert all("出处：" in r["text"] for r in cards.values()), [k for k, r in cards.items() if "出处：" not in r["text"]]
        assert not any(k.startswith("bpml:old:") for k in cards)
        print("结构：三条泳道、流程、网关、决策、问题、顶上一行、各台 Host 都对；", len(cards), "张卡片，", len(links), "条连线")

        # 没变：不推，不写。
        size, stamp = os.path.getsize(f"{d}/records"), os.stat(canvas).st_mtime_ns
        code, out, err = go()
        assert code == 0 and json.loads(out)["push"] == 0 and json.loads(out)["canvas"] == "没变", out
        assert (size, stamp) == (os.path.getsize(f"{d}/records"), os.stat(canvas).st_mtime_ns)
        print("没变：不推记录，不写画布")

        # 一件活不在了：它的记录推 gone，只推一次；排在后面的 i 补上来。
        os.unlink(f"{host}/crew/h-task.md")
        code, out, err = go()
        gone = json.loads(out)["gone"]
        assert code == 0 and gone and all(g.startswith("bpml-h-") for g in gone), out
        assert "i" in [t["task"] for t in json.loads(out)["tasks"]]
        assert json.loads(go()[1])["gone"] == []
        print("去掉的活推 gone：", len(gone), "条")

        # 出错：中心读不到、这台的终端读不到、Host 目录不对：打一行，什么都不动。
        size, stamp = os.path.getsize(f"{d}/records"), os.stat(canvas).st_mtime_ns
        file(f"{host}/crew/c-task.md", SHEET.format(title="改了标题", said="x"))
        for extra, broken in (({"FAKE_DOWN": "1"}, None), ({}, "ls"), ({}, "host")):
            if broken == "ls":
                put("ls", {**ls, "1": {"ok": False, "message": "服务没开"}})
            if broken == "host":
                put("ls", ls)
                p = subprocess.run([sys.executable, f"{HERE}/canvas-bpml.py", "--canvas", canvas, "--host", f"{d}/nowhere", "--now", str(NOW)], env=env, capture_output=True, text=True)
                code, out, err = p.returncode, p.stdout, p.stderr
            else:
                code, out, err = go(**extra)
            assert code == 1 and out == "" and len(err.strip().splitlines()) == 1, (code, out, err)
            print("出错：", err.strip())
        assert (size, stamp) == (os.path.getsize(f"{d}/records"), os.stat(canvas).st_mtime_ns)
        print("出错时原画布和记录都没动")
    print("都过了")


if __name__ == "__main__":
    main()
