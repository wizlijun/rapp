# Gemini CLI P0 录像

规格：`docs/superpowers/specs/2026-12-27-rapp-gemini-cli-design.md` §2。

本机没有 Gemini 账号，沙箱也没有伪终端，所以这样录：真的 gemini（npm `@google/gemini-cli` 0.74.1）连本机假接口，跑在管道上，预加载一段代码让它以为连着终端。画面和标题是 gemini 自己画的，模型是假的。

```sh
R=$TMPDIR/gp0; mkdir -p $R/home/.gemini $R/ws $R/raw
echo '{"security":{"auth":{"selectedType":"gemini-api-key"}}}' > $R/home/.gemini/settings.json
node probes/gemini-p0/fake.mjs 18766 $R/fake.log &            # 假接口
ENV="GEMINI_CLI_HOME=$R/home GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:18766 GEMINI_API_KEY=fake NO_PROXY=127.0.0.1"
cd $R/ws && env $ENV SHIM_COLS=100 SHIM_ROWS=32 TERM=xterm-256color \
  node <仓库>/probes/gemini-p0/drive.mjs $R/raw/x steps.json -- node --require <仓库>/probes/gemini-p0/tty-shim.cjs <gemini.js>
python3 -I probes/gemini-p0/oscs.py $R/raw/x.bin               # 标题和别的 OSC
python3 -I probes/gemini-p0/cut.py $R/raw/x $R/raw/y 58581 798780  # 去掉中间只是转圈的一段
python3 -I probes/gemini-p0/onlcr.py $R/raw/y rust/term/testdata/ps/gemini-turns  # 补上真终端的 CR
```

`steps.json` 是一串步骤：`{"wait": "正则", "raw": true, "fresh": true, "sleep": 秒, "keys": ["1"], "text": "CMD touch a.txt"}`。`raw` 对原始字节（含标题）匹配，`fresh` 只看上一步写入之后来的。假接口认的话见 `fake.mjs` 开头。

第一次在一个目录里跑会问「信任这个目录吗」，按 `1`；它会自己重启一次。
