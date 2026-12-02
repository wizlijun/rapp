#!/usr/bin/env python3
"""Builds the short-utterance corpus (short-utterance design, docs/superpowers/specs/2026-12-02-rapp-wx-short-utterance-design.md):
40 short phrases and 10 sentences in each of macOS's nine mainland-Mandarin voices, as 16 kHz wav files cut to the
speech (<name>.sp.wav), plus items.json. Usage: gen.py <out dir>. Needs macOS `say`."""
import subprocess, wave, struct, os, sys, json, math
out = sys.argv[1]
os.makedirs(out, exist_ok=True)
short = ["好的","可以","继续","是的","不是","谢谢","提交","测试","运行","停止","退出","撤销","重试","确认","取消","发送","删除","没问题","再来一次","打开终端",
         "不用了","对的","开始","算了","等一下","明白","合并","编译","部署","回滚","你好","收到","不对","重新来","先别动","看日志","下一步","上一页","全选","复制"]
long = ["帮我把这个函数改成异步的，然后跑一下测试","今天下午三点开会，记得把报告带上","这个问题的原因是缓存没有及时刷新",
        "请把上一次提交的修改撤销掉，然后重新编译一遍","我觉得这个方案可以，但是要先和产品确认一下","把日志里出错的那几行找出来给我看看",
        "明天早上九点提醒我给客户打电话","这段代码的性能不太好，能不能优化一下","先别合并，等测试全部通过以后再说","帮我查一下最近一周的部署记录"]
voices = ["Tingting","Eddy (Chinese (China mainland))","Flo (Chinese (China mainland))","Reed (Chinese (China mainland))",
          "Sandy (Chinese (China mainland))","Shelley (Chinese (China mainland))","Grandma (Chinese (China mainland))",
          "Grandpa (Chinese (China mainland))","Rocko (Chinese (China mainland))"]
items = []
for vi, v in enumerate(voices):
    for kind, lst in (("s", short), ("l", long)):
        for i, t in enumerate(lst):
            name = f"{kind}{i:02d}_v{vi}"
            raw = os.path.join(out, name + ".raw.wav")
            if not os.path.exists(raw):
                subprocess.run(["say", "-v", v, "--file-format=WAVE", "--data-format=LEI16@16000", "-o", raw, t], check=True)
            w = wave.open(raw); n = w.getnframes(); pcm = list(struct.unpack("<%dh" % n, w.readframes(n))); w.close()
            # tight speech boundaries: 10 ms frames, -35 dB below the loudest frame
            fr = [math.sqrt(sum(x*x for x in pcm[k:k+160]) / 160) for k in range(0, len(pcm) - 159, 160)]
            th = max(fr) * 10 ** (-35 / 20)
            on = [k for k, r in enumerate(fr) if r > th]
            a, b = on[0] * 160, (on[-1] + 1) * 160
            speech = pcm[a:b]
            sw = wave.open(os.path.join(out, name + ".sp.wav"), "wb"); sw.setnchannels(1); sw.setsampwidth(2); sw.setframerate(16000)
            sw.writeframes(struct.pack("<%dh" % len(speech), *speech)); sw.close()
            items.append({"name": name, "text": t, "kind": kind, "voice": vi, "ms": len(speech) // 16})
json.dump(items, open(os.path.join(out, "items.json"), "w"), ensure_ascii=False)
print(len(items), sum(i["ms"] for i in items if i["kind"] == "s") / sum(1 for i in items if i["kind"] == "s"), "ms avg short")
