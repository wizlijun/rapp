#!/usr/bin/env python3
"""画布「昨天今天接下来」的测试：临时 git 仓库加假的 rapp，不碰真的。跑法：python3 scripts/test-canvas-days.py"""
import datetime, importlib.util, json, os, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("live_test", f"{HERE}/test-canvas-live.py")
base = importlib.util.module_from_spec(spec)
spec.loader.exec_module(base)

TODAY = datetime.datetime(2026, 12, 16, 12, 0)
FIXES = """- [%s] SF-261215-01 | 2026-12-15 | 列表 · 停止的卡堆满 | 要改
- [%s] SF-261215-02 | 2026-12-15 | 设置 · 字太小 | 要改
- [ ] SF-261213-31 | 2026-12-13 | 安全 · 绕开批准的老漏洞 | 要改
- [ ] SF-261214-09 | 2026-12-14 | 输入框 · 光标跳走 | 要改
"""
TODO = """# 计划
## 有期限：2027-01-08 起发的版本，去掉旧写法
- [ ] 列出没升级的设备
## 有期限：2027-09-01 起的事
- [ ] 还早
## 终端退出：真机检查（分支 fix/x）
- [ ] 点退出
- [x] 点取消
## 画布交给 Windows 机器
- [x] 做完的
- [ ] 设备验收
"""


def main():
    with tempfile.TemporaryDirectory() as d:
        repo = f"{d}/repo"
        os.makedirs(f"{repo}/tasks")
        os.makedirs(f"{repo}/docs/superpowers/plans")
        os.makedirs(f"{d}/bin")

        def git(*a, at=None):
            env = {**os.environ, "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_NOSYSTEM": "1"}
            for who in ("AUTHOR", "COMMITTER"):
                env |= {f"GIT_{who}_NAME": "t", f"GIT_{who}_EMAIL": "t@t"} | ({f"GIT_{who}_DATE": f"@{int(at.timestamp())} +0000"} if at else {})
            return subprocess.run(["git", *a], cwd=repo, env=env, check=True, capture_output=True, text=True).stdout.strip()

        def put(path, text):
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)

        def commit(msg, at):
            git("add", "-A")
            git("commit", "-q", "--allow-empty", "-m", msg, at=at)
            return git("rev-parse", "--short", "HEAD")

        def merge(msg, branch, at):
            git("checkout", "-q", "-b", branch)
            commit("work", at)
            git("checkout", "-q", "main")
            git("merge", "-q", "--no-ff", "-m", f"merge: {msg}（{branch}）", branch, at=at)
            return git("rev-parse", "--short", "HEAD")

        yday = TODAY - datetime.timedelta(days=1)
        git("init", "-q", "-b", "main")
        put(f"{repo}/tasks/small-fixes.md", FIXES % (" ", " "))
        put(f"{repo}/tasks/todo.md", TODO)
        put(f"{repo}/docs/superpowers/plans/2026-12-14-who.md", "# 能力目录实现计划\n在分支 feat/who 上做\n- [ ] 一\n- [ ] 二\n")
        put(f"{repo}/docs/superpowers/plans/2026-12-14-old.md", "# 早合了的 Implementation Plan\nfeat/old\n- [ ] 没人打勾\n")
        commit("docs: 起头", yday - datetime.timedelta(days=1))
        merge("早合了的", "feat/old", yday - datetime.timedelta(days=1))
        fix1 = merge("停止的卡不再占格", "fix/sf-261215-01", yday.replace(hour=0, minute=1))
        merge("修 clippy", "fix/lint", yday)
        for i in range(3):
            merge(f"昨天的功能 {i}", f"feat/y{i}", yday.replace(hour=13 + i))
        put(f"{repo}/tasks/small-fixes.md", FIXES % ("x", "x"))
        tick = commit("docs(tasks): 两条做完", yday.replace(hour=20))
        rel = [commit(f"release: 0.15.{n}", yday.replace(hour=21, minute=n)) for n in (8, 9, 10)]
        merge("main 合进来", "nobranch", yday.replace(hour=22))
        late = merge("零点前一分钟合的", "feat/late", yday.replace(hour=23, minute=59))
        new = merge("今天合的", "feat/new", TODAY.replace(hour=0, minute=0))
        merge("会话还在做、先合了一部分", "feat/x", TODAY.replace(hour=1))

        put(f"{d}/bin/rapp", base.FAKE)
        os.chmod(f"{d}/bin/rapp", 0o755)
        put(f"{d}/device-names.json", json.dumps({"names": {"1": {"name": "书房"}, "2": {"name": "客厅"}}}))
        put(f"{d}/ls.json", json.dumps({k: base.LS[k] for k in ("1", "2")}))
        put(f"{d}/screens.json", json.dumps(base.SCREENS))
        canvas, board = f"{d}/在干活.canvas", f"{d}/昨天今天接下来.canvas"
        env = {**os.environ, "PATH": f"{d}/bin:" + os.environ["PATH"], "FAKE": d, "RAPP_LOCAL": d, "TMPDIR": d}

        def go(at, root=repo):
            p = subprocess.run([sys.executable, f"{HERE}/canvas-live-sessions.py", "--canvas", canvas, "--repo", root, "--now", str(int(at.timestamp()))],
                               env=env, capture_output=True, text=True)
            return p.returncode, json.loads(p.stdout or "null"), p.stderr

        def nodes():
            with open(board, encoding="utf-8") as f:
                return {n["id"]: n for n in json.load(f)["nodes"]}

        def records():
            with open(f"{d}/records", encoding="utf-8") as f:
                return [json.loads(l) for l in f]

        code, out, err = go(TODAY)
        assert code == 0, err
        got = out["days"]
        print(json.dumps(got, ensure_ascii=False, indent=1))
        old, now, nxt = got["昨天做完的"], got["今天在做的"], got["接下来的计划"]
        # 昨天：版本合成一张在最前，合并从新到旧；clippy 那种和放不下的不出；有合并的小修只出一张。
        assert old[0] == f"发了 0.15.8、9、10，共 3 版（{' · '.join(rel)}）", old[0]
        assert old[1] == f"零点前一分钟合的（{late}）" and len(old) == 6 and got["没放下的"]["昨天"] == 2, old
        assert f"停止的卡不再占格（small-fixes 第 1 行 · {fix1}）" in old and not any("clippy" in c or "main 合进来" in c for c in old)
        # 今天：会话在前（等人点头的最先），Host 自己的不算，合并在后；win-canvas 在 worktree x 里，feat/x 的合并不再出一张。
        assert [c.split("（")[0] for c in now] == ["在做：老布 派的：win-canvas · 客厅", "在做：森·太一 派的：SF-261213-31 安全 · Host 能绕开批准的 4 个老漏洞 · 书房", "在做：发版与官网 · 书房", "今天合的"], now
        assert now[-1] == f"今天合的（{new}）" and "（2/w）" in now[0]
        # 接下来：太远的期限不放，合过的计划不放，正在做的小修不再放，真机检查合成一张。
        assert nxt == ["2027-01-08 起发的版本，去掉旧写法（todo 第 3 行 · 剩 1 条）", "输入框 · 光标跳走（small-fixes 第 4 行）", "能力目录（计划 2026-12-14-who · 剩 2 步）",
                       "最近改的 1 处，到真机上过一遍（todo 第 7 行 · 共 1 条）", "收尾：画布交给 Windows 机器（todo 第 11 行 · 剩 1 条）"], nxt
        n = nodes()
        assert n["col-1"]["label"].startswith("昨天做完的 · 12-15") and n["col-2"]["label"] == "今天在做的 · 12-16"
        assert n["now"]["rapp"]["source"]["gather"]["key"] == "today:" and n["c2-1"]["y"] >= n["now"]["y"] + n["now"]["height"]
        assert {r["ref"]["session"] for r in records() if r["key"].startswith("today:")} == {"1/a", "1/r", "2/w"}
        print("三栏、上限、出处都对")

        # 没变：不推，不写。
        size, stamp = os.path.getsize(f"{d}/records"), os.stat(board).st_mtime_ns
        code, out, err = go(TODAY)
        assert out["push"] == 0 and out["days_canvas"] == "没变", out
        assert (size, stamp) == (os.path.getsize(f"{d}/records"), os.stat(board).st_mtime_ns)
        print("没变：不推记录，不写画布")

        # 跨过午夜：23:59 还是原样，00:00 起今天的变昨天的。
        assert go(TODAY.replace(hour=23, minute=59))[1]["days_canvas"] == "没变"
        code, out, err = go(TODAY.replace(day=17, hour=0, minute=0))
        assert out["days"]["昨天做完的"][1:] == [f"今天合的（{new}）"] and len(out["days"]["今天在做的"]) == 3, out["days"]
        assert nodes()["col-1"]["label"] == "昨天做完的 · 12-16" and nodes()["col-2"]["label"] == "今天在做的 · 12-17"
        print("跨过午夜：昨天和今天跟着变")

        # 没有合并的小修，勾上那天也算做完。
        git("reset", "-q", "--hard", rel[0])
        yonly = go(TODAY)[1]["days"]["昨天做完的"]
        assert f"设置 · 字太小（small-fixes 第 2 行 · {tick}）" in yonly, yonly
        print("没有合并的小修：按勾上的那天算")

        # 会话多、合并也多：会话最多占到留下 3 张给合并。
        for i in range(4):
            merge(f"今天的功能 {i}", f"feat/t{i}", TODAY)
        ls = {k: dict(base.LS[k]) for k in ("1", "2")}
        ls["1"]["terms"] = [base.term(f"s{i}", f"活 {i}", "/Users/b/nowhere/git/rapp", "working") for i in range(8)]
        put(f"{d}/ls.json", json.dumps(ls))
        out = go(TODAY)[1]["days"]
        now = out["今天在做的"]
        assert len(now) == 6 and sum(c.startswith("在做：") for c in now) == 3 and out["没放下的"] | {"昨天": 0, "接下来": 0} == {"昨天": 0, "在做": 6, "今天合并": 1, "接下来": 0}, out
        assert "另外 6 个" in nodes()["now"]["label"]
        print("会话和合并都多：还是 6 张，写明没放下几件")

        # git 读不出来：这张不动、在做的记录不撤，「在干活」照常刷新。
        stamp = os.stat(board).st_mtime_ns
        code, out, err = go(TODAY, root=d)
        assert code == 1 and out["canvas"] == "没变" and out["gone"] == [] and len(err.strip().splitlines()) == 1 and stamp == os.stat(board).st_mtime_ns, (code, out, err)
        print("出错：", err.strip()[:40])
    print("都过了")


if __name__ == "__main__":
    main()
