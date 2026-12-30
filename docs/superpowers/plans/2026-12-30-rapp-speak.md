# rapp speak Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `rapp speak <谁> -- <话>` streams a Host's voice (WAV) from the LLM gateway's `tts-lite` to stdout or a file; `rapp speak check` says whether it can work here.

**Architecture:** A new full-only CLI command. `speak.rs` parses, reads `local/llm.json`, resolves 谁 to a device id (digits as they are, names through `chat_ls` and `mcp::pick`), and talks HTTP/1.1 to the gateway itself over a tokio `TcpStream` (as `center.rs` does): no proxy, no redirect, chunked bodies decoded as they arrive. `speak_wav.rs` fixes the streamed header's lengths for `--out`. `speak_check.rs` gathers four facts and judges each with a function that does no IO.

**Tech Stack:** Rust, tokio, serde_json; tests with a fake gateway (tokio `TcpListener` writing chunked WAV) and the fake service of `rust/cli/tests/mcp.rs`.

**Spec:** `docs/superpowers/specs/2026-12-30-rapp-speak-design.md` (with §10, what the §8 checks changed). Paired: `2026-12-30-rapp-tts-design.md` §6, §11.

## Global Constraints

- Request: `POST <网关地址>/v1/audio/speech`, `Authorization: Bearer <key>`, body `{"model":"tts-lite","input":<话>,"voice":<设备号>,"response_format":"wav","stream":true}` (R3.3).
- Text 1–2000 chars; `--` words joined by one space; `-` reads stdin (R3.2).
- Limits: 20 s to the first audio byte, 20 s between pieces after it (§10), 120 s in all (R3.7); `check` 30 s in all (R5.2).
- Exit: 0 said, 1 not done, 2 usage, 6 risk card (R3.9); `check` 0 / 8 / 1 (§5).
- `--json` also without `--out` (spec §10.1, added mid-way): a failure is then one JSON line on stderr, stdout only ever WAV; tts §11 codes pass through as they are.
- rapp's own codes and words exactly as R3.10's table.
- The words never reach a log or the audit (R3.11); the key is in the request header only, never in any output (R3.12); only `llm.json`'s address (R3.13).
- Full build only (`#[cfg(feature = "full")]`); edge check must still build. No `cfg(windows)` code.

## Review Focus

- A gateway that answers 200 but with a JSON body (a misconfigured upstream): not audio → `bad_audio`, nothing on stdout. Test in Task 2 (`json_200_is_not_audio`).
- A stream that breaks off mid-chunk: failure (exit 1), and `--out` leaves no file. Test in Task 2 (`cut_off_is_a_failure`) and Task 4 (`out_failure_leaves_no_file`).
- An `llm.json` written by hand as `localhost:28001/` (no scheme, trailing slash) is the usual one: it must work as the app reads it. Test in Task 1 (`urls_as_the_app_reads_them`).
- A gateway message that quotes the key back: the key is cut out of every line printed. Test in Task 2 (`key_never_in_a_message`).
- stdout closed while the gateway keeps sending: out within 1 s. Test in Task 4 (`closed_stdout_ends_it`).

---

### Task 1: Parsing, `llm.json`, the request (T1, T7, R3.3)

**Files:** Create `rust/cli/src/speak.rs`; modify `rust/cli/src/args.rs` (`Cmd::Speak(crate::speak::What)`, usage lines), `rust/cli/src/main.rs` (`mod speak`, dispatch, `"speak"` in the JSON-usage list).

**Interfaces — Produces:**
- `pub enum Text { Words(String), Stdin }`; `pub enum What { Say { who: String, text: Text, out: Option<PathBuf>, json: bool }, Check { json: bool } }`
- `pub fn parse(rest: &[String]) -> Result<What, String>`; `pub fn checked_text(s: &str) -> Result<String, String>`
- `pub struct Gateway { host, port, prefix, key }` (Debug hides the key); `pub enum Loaded { Ok(Gateway), Missing, Bad, Https, Unreadable }`; `pub fn gateway_of(url: &str, key: &str) -> Loaded`; `pub fn load(local: &Path) -> Loaded`
- `pub fn speech_body(text: &str, voice: &str) -> String`; `pub fn request(g: &Gateway, method: &str, path: &str, body: Option<&str>) -> Vec<u8>`

- [ ] Tests: `parses_the_three_forms` (`小三 -- 你好 世界` → Words("你好 世界"); `785642303 --out a.wav --json -` → Stdin; `check --json`); `bad_usage` (no 谁; empty and whitespace words; 2001 chars; `-` plus words; `--speed`; `check --out x`); `urls_as_the_app_reads_them` (`localhost:28001/` → localhost:28001 prefix ""; `http://[::1]:9/gw` → prefix "/gw"; `https://x` → Https; `ftp://x`, `http://u@x`, empty key → Bad); `llm_json_states` (missing → Missing; `{}`/garbage → Bad; mode 000 → Unreadable, skipped as root); `request_is_exact` (request line, Host, Authorization, Content-Length, body fields).
- [ ] Run `cargo test -p rapp-cli speak::` → fail; implement; pass.
- [ ] Commit.

### Task 2: Talking to the gateway (T2, T6, A2, A4)

**Files:** `rust/cli/src/speak.rs`.

**Interfaces — Produces:**
- `pub struct Chunked` with `fn feed(&mut self, input: &[u8], out: &mut Vec<u8>) -> Result<(), ()>`, `fn done(&self) -> bool`
- `pub struct Limits { first: Duration, stall: Duration, total: Duration }`, `Limits::SPEAK`
- `pub trait Sink { fn put(&mut self, piece: &[u8]) -> std::io::Result<bool> }` (false: enough)
- `pub struct Fail { code: String, message: String }`; `pub fn refusal(status: u16, body: &[u8], key: &str) -> Fail`
- `pub async fn fetch(g: &Gateway, body: &str, limits: Limits, sink: &mut dyn Sink) -> Result<Got, Fail>` (`Got { ms_first, ms_total, bytes }`); `pub async fn models(g: &Gateway, wait: Duration) -> Result<Vec<String>, Fail>`

- [ ] Tests: `chunked_in_any_cut` (every split point of a 3-chunk body gives the same bytes; extensions and trailers); `refusals_say_the_right_thing` (401 invalid_api_key → gateway_auth; 404 model_not_found → no_tts; 404 E-NO-VOICE, 503 E-BUSY → that code and the service's message; 502 upstream_unreachable → its message; 500 text/plain → gateway_error); `key_never_in_a_message`; `json_200_is_not_audio`; `cut_off_is_a_failure`; `no_redirect_followed` (307 → gateway_error, the other server gets nothing); `first_wait_and_stall` (short Limits: silent gateway → timeout; one piece then silence → timeout); `refused_connect` → gateway_unreachable with host:port.
- [ ] Run, implement, pass, commit.

### Task 3: WAV for `--out` (T4)

**Files:** Create `rust/cli/src/speak_wav.rs`.

**Interfaces — Produces:** `pub struct Fmt { channels: u16, sample_rate: u32, bits: u16 }`; `pub fn finish(bytes: &[u8]) -> Result<(Vec<u8>, Fmt), &'static str>`.

- [ ] Tests: `streamed_header_gets_its_lengths` (0xFFFFFFFF lengths → 36+n and n); `odd_tail_dropped`; `other_chunks_before_data`; `not_pcm_wav_refused`.
- [ ] Run, implement, pass, commit.

### Task 4: The command, end to end (T3, T5, T8, T9, R3.1, R3.11)

**Files:** `rust/cli/src/speak.rs` (`pub async fn run(what: What) -> !`), `rust/cli/src/mcp.rs` (`host_of`, `pick` → `pub(crate)`); create `rust/cli/tests/speak.rs`.

- 谁: all ASCII digits → that device id; else `chat_ls` → `mcp::host_of` → `mcp::pick`; not found → `no_host`, more than one → `ambiguous`, service not there → `no_service` (exit 1).
- `ipc::risk_check()` before anything else.
- `RAPP_SPEAK_DEBUG=1`: one stderr line `rapp speak: voice=… chars=… ms_first=… ms_total=… result=…`.

- [ ] Tests (binary, `RAPP_LOCAL` in a temp dir): `streams_before_the_second_piece`; `name_becomes_device_id`; `out_writes_a_whole_wav` + `--json` fields; `out_failure_leaves_no_file`; `silent_gateway_ends_in_20_s`; `closed_stdout_ends_it` (≤ 1 s, gateway sees the close); `refusals_end_with_1`; `no_llm_json`; `risk_card_sends_nothing` (exit 6, gateway got 0 connections); `nothing_leaks` (text and key absent from every file under the temp root except llm.json, and from stdout/stderr; env `RAPP_LLM_URL`, `OPENAI_BASE_URL`, `http_proxy` set to a second fake: it gets nothing).
- [ ] Run, implement, pass, commit.

### Task 5: `rapp speak check` (T10, §5)

**Files:** Create `rust/cli/src/speak_check.rs`.

**Interfaces — Produces:** `pub fn endpoint(l: &Loaded) -> Line`, `pub fn gateway(r: Option<&Result<Vec<String>, Fail>>) -> Line`, `pub fn tts(r: Option<&Result<Vec<String>, Fail>>) -> Line`, `pub fn trial(t: &Trial) -> Line`, `pub fn render`, `pub fn to_json`, `pub fn exit_code`, `pub async fn run(json: bool) -> i32`.
- Trial: this device's Host first, then the others of `chat_ls`; the first that is not `E-NO-VOICE`; read to the first audio byte and hang up (R5.1).

- [ ] Tests: each line good and bad; > 2000 ms → !; all E-NO-VOICE → ?; exit 0/8/1; JSON shape; binary `check_against_the_fake`.
- [ ] Run, implement, pass, commit.

### Task 6: Gates and report

- [ ] `cargo test -p rapp-cli`, clippy `-D warnings` (macOS and Windows cross, exclusions as `scripts/check-windows.ps1`), edge check.
- [ ] Spec §10 records what the checks changed; report to `crew/rapp-speak-report.md`.
