//! The adapters against samples of what the CLIs write (names and texts made up).

use super::*;

fn file(dir: &Path, name: &str, lines: &[Value]) -> PathBuf {
    let p = dir.join(name);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).unwrap();
    }
    let text: String = lines.iter().map(|l| l.to_string() + "\n").collect();
    std::fs::write(&p, text).unwrap();
    p
}

fn append(p: &Path, text: &str) {
    use std::io::Write;
    std::fs::OpenOptions::new().append(true).open(p).unwrap().write_all(text.as_bytes()).unwrap();
}

fn claude_msg(id: &str, req: &str, at: &str, out: u64) -> Value {
    json!({"type":"assistant","sessionId":"s1","timestamp":at,"cwd":"/w/rapp","isSidechain":false,"requestId":req,
        "message":{"id":id,"model":"claude-opus-5-5","usage":{"input_tokens":2,"cache_creation_input_tokens":100,
        "cache_read_input_tokens":50,"output_tokens":out,"cache_creation":{"ephemeral_1h_input_tokens":100,"ephemeral_5m_input_tokens":0}}}})
}

#[test]
fn claude_counts_a_message_once_and_takes_the_title() {
    let d = tempfile::tempdir().unwrap();
    let p = file(d.path(), "projects/-w-rapp/s1.jsonl", &[
        json!({"type":"user","sessionId":"s1","timestamp":"2026-12-01T10:00:00Z","cwd":"/w/rapp","message":{"role":"user","content":"<command-name>/clear</command-name>"}}),
        json!({"type":"user","sessionId":"s1","timestamp":"2026-12-01T10:00:01Z","cwd":"/w/rapp","message":{"role":"user","content":"修一下断线重连\n细节如下"}}),
        claude_msg("m1", "r1", "2026-12-01T10:00:05Z", 10),
        claude_msg("m1", "r1", "2026-12-01T10:00:06Z", 10),
        claude_msg("m2", "r2", "2026-12-01T10:01:00Z", 20),
    ]);
    let mut seen = Seen::default();
    let mut b = Batch::default();
    claude_scan(&p, &mut seen, &mut b);
    let used: Vec<&Ev> = b.evs.iter().filter(|e| e.usage.is_some()).collect();
    assert_eq!(used.len(), 2, "{:?}", b.evs);
    let (model, t) = used[0].usage.clone().unwrap();
    assert_eq!(model, "claude-opus-5-5");
    assert_eq!(t, Tokens { input: 2, cache_write: 100, write_1h: 100, cache_read: 50, output: 10 });
    assert!(b.metas.iter().any(|(_, s, m)| s == "s1" && m.title.as_deref() == Some("修一下断线重连")));
    assert!(!b.metas.iter().any(|(_, _, m)| m.title.as_deref().is_some_and(|t| t.starts_with('<'))));
    // The same message in the next write is still counted once; a new one is counted.
    append(&p, &(claude_msg("m2", "r2", "2026-12-01T10:01:01Z", 20).to_string() + "\n"));
    append(&p, &(claude_msg("m3", "r3", "2026-12-01T10:02:00Z", 30).to_string() + "\n"));
    let mut b = Batch::default();
    claude_scan(&p, &mut seen, &mut b);
    assert_eq!(b.evs.iter().filter(|e| e.usage.is_some()).count(), 1);
}

/// A reply as Gemini CLI 0.74.1 writes it into `~/.gemini/tmp/<project>/chats/session-*.jsonl`: once when it comes, and
/// again with its tool calls.
fn gemini_reply(id: &str, at: &str, out: u64, calls: bool) -> Value {
    let mut v = json!({"id":id,"timestamp":at,"type":"gemini","content":"","thoughts":[],
        "tokens":{"input":1200,"output":out,"cached":200,"thoughts":30,"tool":5,"total":1235 + out},"model":"gemini-3.1-pro-preview"});
    if calls {
        v["toolCalls"] = json!([{"id":"run_shell_command_1","name":"run_shell_command","args":{"command":"ls"},"status":"scheduled"}]);
    }
    v
}

#[test]
fn gemini_counts_a_reply_once_and_takes_the_title_and_the_directory() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("notes")).unwrap();
    std::fs::write(d.path().join("notes/.project_root"), "/w/notes").unwrap();
    let p = file(d.path(), "notes/chats/session-2026-12-26T16-30-2bd9b73e.jsonl", &[
        json!({"sessionId":"2bd9b73e-4114-48f0-89df-338bbcb8615e","projectHash":"d009","startTime":"2026-12-26T16:30:18.557Z","lastUpdated":"2026-12-26T16:30:18.557Z","kind":"main"}),
        json!({"id":"u0","timestamp":"2026-12-26T16:30:18.557Z","type":"user","content":[{"text":"<session_context>\nThis is the Gemini CLI.\n</session_context>"}]}),
        json!({"$set":{"lastUpdated":"2026-12-26T16:30:18.558Z"}}),
        json!({"id":"u1","timestamp":"2026-12-26T16:30:20.969Z","type":"user","content":[{"text":"整理一下笔记\n细节如下"}]}),
        gemini_reply("g1", "2026-12-26T16:30:22.358Z", 7, false),
        gemini_reply("g1", "2026-12-26T16:30:22.358Z", 7, true),
        gemini_reply("g2", "2026-12-26T16:30:25.000Z", 9, false),
    ]);
    assert_eq!(gemini_files(d.path()), std::slice::from_ref(&p));
    let mut seen = Seen::default();
    let mut b = Batch::default();
    gemini_scan(&p, &mut seen, &mut b);
    let used: Vec<&Ev> = b.evs.iter().filter(|e| e.usage.is_some()).collect();
    assert_eq!(used.len(), 2, "{:?}", b.evs);
    let session = "2bd9b73e-4114-48f0-89df-338bbcb8615e";
    assert!(b.evs.iter().all(|e| e.provider == Provider::Gemini && e.session == session && !e.sub));
    let (model, t) = used[0].usage.clone().unwrap();
    assert_eq!(model, "gemini-3.1-pro-preview");
    // What it read from a cache is in its input; what it thought, and its tools' input, count as output and input.
    assert_eq!(t, Tokens { input: 1005, cache_write: 0, write_1h: 0, cache_read: 200, output: 37 });
    assert!(b.metas.iter().any(|(p, s, m)| *p == Provider::Gemini && s == session && m.title.as_deref() == Some("整理一下笔记")));
    assert!(b.metas.iter().any(|(_, _, m)| m.cwd.as_deref() == Some("/w/notes")));
    assert!(!b.metas.iter().any(|(_, _, m)| m.title.as_deref().is_some_and(|t| t.starts_with('<'))));
    // Written again, and a new one: only the new one counts, in the same session.
    append(&p, &(gemini_reply("g2", "2026-12-26T16:30:25.000Z", 9, true).to_string() + "\n"));
    append(&p, &(gemini_reply("g3", "2026-12-26T16:31:00.000Z", 3, false).to_string() + "\n"));
    let mut b = Batch::default();
    gemini_scan(&p, &mut seen, &mut b);
    let used: Vec<&Ev> = b.evs.iter().filter(|e| e.usage.is_some()).collect();
    assert_eq!((used.len(), used[0].session.as_str()), (1, session));
    assert_eq!(used[0].usage.as_ref().unwrap().1.output, 33);
}

#[test]
fn gemini_is_counted_now() {
    assert_eq!(Provider::of("gemini"), Some(Provider::Gemini));
    assert!(ALL.contains(&Provider::Gemini) && !LATER.iter().any(|(id, _)| *id == "gemini"));
    assert_eq!((Provider::Gemini.name(), Provider::Gemini.exe(), Provider::Gemini.linkable()), ("Gemini CLI", "gemini", false));
    assert!(!Provider::Gemini.caps().contains(&"quota"), "its quota needs its sign-in, which is not read");
}

#[test]
fn a_half_written_line_waits() {
    let d = tempfile::tempdir().unwrap();
    let p = file(d.path(), "projects/x/s1.jsonl", &[claude_msg("m1", "r1", "2026-12-01T10:00:05Z", 10)]);
    let whole = claude_msg("m2", "r2", "2026-12-01T10:00:09Z", 5).to_string();
    append(&p, &whole[..20]);
    let mut seen = Seen::default();
    let mut b = Batch::default();
    claude_scan(&p, &mut seen, &mut b);
    assert_eq!(b.evs.len(), 1);
    append(&p, &(whole[20..].to_string() + "\n"));
    let mut b = Batch::default();
    claude_scan(&p, &mut seen, &mut b);
    assert_eq!(b.evs.len(), 1);
    assert_eq!(b.evs[0].usage.as_ref().unwrap().1.output, 5);
}

#[test]
fn a_file_read_again_from_the_start_gives_nothing_twice() {
    let d = tempfile::tempdir().unwrap();
    let p = file(d.path(), "projects/x/s1.jsonl", &[claude_msg("m1", "r1", "2026-12-01T10:00:05Z", 10)]);
    let mut seen = Seen::default();
    claude_scan(&p, &mut seen, &mut Batch::default());
    // Replaced by a new file with the old line and a new one.
    std::fs::remove_file(&p).unwrap();
    let p = file(d.path(), "projects/x/s1.jsonl", &[claude_msg("m1", "r1", "2026-12-01T10:00:05Z", 10), claude_msg("m2", "r2", "2026-12-01T10:05:00Z", 7)]);
    let mut b = Batch::default();
    claude_scan(&p, &mut seen, &mut b);
    assert_eq!(b.evs.len(), 1, "{:?}", b.evs);
    assert_eq!(b.evs[0].usage.as_ref().unwrap().1.output, 7);
}

#[test]
fn claude_subagents_are_their_parents_subtasks() {
    let d = tempfile::tempdir().unwrap();
    file(d.path(), "projects/x/s1.jsonl", &[claude_msg("m1", "r1", "2026-12-01T10:00:05Z", 10)]);
    let mut sub = claude_msg("m9", "r9", "2026-12-01T10:00:30Z", 3);
    sub["isSidechain"] = json!(true);
    file(d.path(), "projects/x/s1/subagents/agent-1.jsonl", &[sub]);
    let files = claude_files(d.path());
    assert_eq!(files.len(), 2);
    let mut b = Batch::default();
    for f in files {
        claude_scan(&f, &mut Seen::default(), &mut b);
    }
    assert!(b.evs.iter().all(|e| e.session == "s1"));
    assert_eq!(b.evs.iter().filter(|e| e.sub).count(), 1);
}

fn codex_lines() -> Vec<Value> {
    vec![
        json!({"timestamp":"2026-12-01T09:00:00Z","type":"session_meta","payload":{"id":"c1","cwd":"/w/app"}}),
        json!({"timestamp":"2026-12-01T09:00:01Z","type":"turn_context","payload":{"model":"gpt-5.3-codex","cwd":"/w/app"}}),
        json!({"timestamp":"2026-12-01T09:00:02Z","type":"event_msg","payload":{"type":"user_message","message":"升级 flutter 依赖"}}),
        json!({"timestamp":"2026-12-01T09:00:10Z","type":"event_msg","payload":{"type":"token_count",
            "info":{"total_token_usage":{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":100,"reasoning_output_tokens":50}},
            "rate_limits":{"primary":{"used_percent":18.0,"window_minutes":300,"resets_at":1796100000},
                           "secondary":{"used_percent":29.0,"window_minutes":10080,"resets_in_seconds":3600},"plan_type":"pro"}}}),
        json!({"timestamp":"2026-12-01T09:01:00Z","type":"event_msg","payload":{"type":"token_count",
            "info":{"total_token_usage":{"input_tokens":1500,"cached_input_tokens":900,"output_tokens":160,"reasoning_output_tokens":50}}}}),
    ]
}

#[test]
fn codex_tokens_are_the_difference_of_the_totals() {
    let d = tempfile::tempdir().unwrap();
    let p = file(d.path(), "sessions/2026/12/01/rollout-2026-12-01T09-00-00-00000000-0000-0000-0000-000000000001.jsonl", &codex_lines());
    assert_eq!(codex_files(d.path()), vec![p.clone()]);
    let mut seen = Seen::default();
    let mut b = Batch::default();
    codex_scan(&p, &mut seen, &mut b);
    let used: Vec<Tokens> = b.evs.iter().filter_map(|e| e.usage.clone()).map(|(m, t)| {
        assert_eq!(m, "gpt-5.3-codex");
        t
    }).collect();
    assert_eq!(used, vec![
        Tokens { input: 600, cache_read: 400, output: 150, ..Default::default() },
        Tokens { input: 0, cache_read: 500, output: 60, ..Default::default() },
    ]);
    assert!(b.evs.iter().all(|e| e.session == "c1"));
    assert!(b.metas.iter().any(|(_, _, m)| m.title.as_deref() == Some("升级 flutter 依赖")));
    let r = b.reading.unwrap();
    assert_eq!(r.plan.as_deref(), Some("chatgpt-pro"));
    assert_eq!(r.windows.len(), 2);
    assert_eq!((r.windows[0].kind.as_str(), r.windows[0].resets_at), ("5h", Some(1796100000)));
    assert_eq!(r.windows[1].kind, "week");
    assert_eq!(r.windows[1].resets_at, Some(r.at + 3600));
    // A resumed session goes on in the same file: only what is new counts, from the saved totals.
    append(&p, &(json!({"timestamp":"2026-12-02T08:00:00Z","type":"event_msg","payload":{"type":"token_count",
        "info":{"total_token_usage":{"input_tokens":1600,"cached_input_tokens":900,"output_tokens":170,"reasoning_output_tokens":50}}}}).to_string() + "\n"));
    let mut b = Batch::default();
    codex_scan(&p, &mut seen, &mut b);
    assert_eq!(b.evs[0].usage.clone().unwrap().1, Tokens { input: 100, output: 10, ..Default::default() });
}

#[test]
fn agy_transcript_counts_turns_cache_compact_and_subagents_without_duplicates() {
    let d = tempfile::tempdir().unwrap();
    // Root conversation `conv-root`: slash command first, then real `<USER_REQUEST>`, multi-turn cached prefix,
    // a `GENERIC` tool step, a `CHECKPOINT` (`/compact`) without a `model` key, and a post-compact turn.
    let root_tp = file(d.path(), "brain/conv-root/.system_generated/logs/transcript.jsonl", &[
        json!({"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-12-17T04:58:07Z","content":"<USER_REQUEST>\n/model\n</USER_REQUEST>"}),
        json!({"step_index":1,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-12-17T04:58:08Z","content":"<USER_REQUEST>\n彻查并修正 agy 用量统计\n细节说明\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nnow\n</ADDITIONAL_METADATA>"}),
        json!({"step_index":2,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-17T04:58:08Z","model":"gemini-4-carbon-high","input_tokens":10191,"cache_read_tokens":0,"output_tokens":320,"thinking":"let us inspect","tool_calls":[{"name":"read_file"}]}),
        json!({"step_index":3,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-17T04:58:13Z","content":"Created At: 2026-12-17T13:58:13+09:00\nCompleted At: 2026-12-17T13:58:14+09:00\nOK"}),
        json!({"step_index":4,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-17T04:58:14Z","model":"gemini-4-carbon-high","input_tokens":3216,"cache_read_tokens":10192,"output_tokens":1271,"thinking":"more","tool_calls":[{"name":"invoke_subagent"}]}),
        json!({"step_index":5,"source":"SYSTEM","type":"CHECKPOINT","status":"DONE","created_at":"2026-12-17T05:02:31Z","input_tokens":55371,"cache_read_tokens":469611,"output_tokens":9332,"content":"summary"}),
        json!({"step_index":6,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-17T05:04:38Z","model":"gemini-4-carbon-high","input_tokens":20023,"cache_read_tokens":0,"output_tokens":677}),
    ]);

    // Subagent `conv-sub` spawned by `conv-root` via `invoke_subagent`, including a `CANCELED` step that still consumed tokens.
    let msg_path = d.path().join("brain/conv-sub/.system_generated/messages/m1.json");
    std::fs::create_dir_all(msg_path.parent().unwrap()).unwrap();
    std::fs::write(&msg_path, json!({
        "id": "m1",
        "recipient": "conv-sub",
        "sender": "conv-root",
        "renderDetails": {"messageTitle": "Message from Parent Agent"},
        "sourceMetadata": {
            "conversationId": "conv-root",
            "rootConversationId": "conv-root",
            "tool": {"toolCall": {"name": "invoke_subagent"}}
        }
    }).to_string()).unwrap();
    file(d.path(), "brain/conv-sub/.system_generated/logs/transcript.jsonl", &[
        json!({"step_index":0,"source":"SYSTEM","type":"SYSTEM_MESSAGE","status":"DONE","created_at":"2026-12-17T04:59:50Z","content":"research prompt"}),
        json!({"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-17T04:59:50Z","model":"gemini-4-hydrogen-tiered-high","input_tokens":4686,"cache_read_tokens":0,"output_tokens":627}),
        json!({"step_index":2,"source":"MODEL","type":"PLANNER_RESPONSE","status":"CANCELED","created_at":"2026-12-17T05:00:05Z","model":"gemini-4-hydrogen-tiered-high","input_tokens":4791,"cache_read_tokens":4687,"output_tokens":214}),
    ]);

    // agy 1.6 `history.jsonl`: slash command, then pre-ID duplicate echo + with-ID line at the exact same timestamp.
    file(d.path(), "history.jsonl", &[
        json!({"display":"/model","timestamp":1797483487000u64,"workspace":"/w/agent","type":"slash_command"}),
        json!({"display":"/model","timestamp":1797483487213u64,"workspace":"/w/agent"}),
        json!({"display":"/model","timestamp":1797483487213u64,"workspace":"/w/agent","conversationId":"conv-root"}),
        json!({"display":"彻查并修正 agy 用量统计","timestamp":1797483488213u64,"workspace":"/w/agent"}),
        json!({"display":"彻查并修正 agy 用量统计","timestamp":1797483488213u64,"workspace":"/w/agent","conversationId":"conv-root"}),
    ]);

    // SQLite `.db` files for both root and subagent: must NOT emit duplicate or idle-WAL events once transcripts exist.
    std::fs::create_dir_all(d.path().join("conversations")).unwrap();
    std::fs::write(d.path().join("conversations/conv-root.db"), b"x").unwrap();
    std::fs::write(d.path().join("conversations/conv-sub.db"), b"x").unwrap();

    let files = agy_files(d.path());
    assert_eq!(files.len(), 2);
    let mut seen_root = Seen::default();
    let mut seen_sub = Seen::default();
    let mut b = Batch::default();
    agy_scan(&files[0], &mut seen_root, &mut b);
    agy_scan(&files[1], &mut seen_sub, &mut b);
    agy_history(d.path(), &mut Seen::default(), &mut b);
    let mut mt = BTreeMap::from([("conv-root".into(), 0), ("conv-sub".into(), 0)]);
    agy_conversations(d.path(), &mut mt, &mut b);

    // Every event folds into `conv-root`; no bogus `/w/agent@YYYY-MM-DD` or orphan `conv-sub` session exists.
    assert!(b.evs.iter().all(|e| e.session == "conv-root"), "{:?}", b.evs);
    assert!(!b.metas.iter().any(|(_, s, _)| s != "conv-root"), "{:?}", b.metas);
    assert!(b.metas.iter().any(|(_, s, m)| s == "conv-root" && m.title.as_deref() == Some("彻查并修正 agy 用量统计")));
    assert!(b.metas.iter().any(|(_, s, m)| s == "conv-root" && m.cwd.as_deref() == Some("/w/agent")));
    assert!(!b.metas.iter().any(|(_, _, m)| m.title.as_deref() == Some("/model")), "{:?}", b.metas);

    let own_usage: Vec<(String, Tokens)> = b.evs.iter().filter(|e| !e.sub).filter_map(|e| e.usage.clone()).collect();
    assert_eq!(own_usage, vec![
        ("gemini-4-carbon-high".into(), Tokens { input: 10191, cache_read: 0, output: 320, ..Default::default() }),
        ("gemini-4-carbon-high".into(), Tokens { input: 3216, cache_read: 10192, output: 1271, ..Default::default() }),
        // CHECKPOINT inherits `gemini-4-carbon-high`.
        ("gemini-4-carbon-high".into(), Tokens { input: 55371, cache_read: 469611, output: 9332, ..Default::default() }),
        ("gemini-4-carbon-high".into(), Tokens { input: 20023, cache_read: 0, output: 677, ..Default::default() }),
    ]);

    let sub_usage: Vec<(String, Tokens)> = b.evs.iter().filter(|e| e.sub).filter_map(|e| e.usage.clone()).collect();
    assert_eq!(sub_usage, vec![
        ("gemini-4-hydrogen-tiered-high".into(), Tokens { input: 4686, cache_read: 0, output: 627, ..Default::default() }),
        ("gemini-4-hydrogen-tiered-high".into(), Tokens { input: 4791, cache_read: 4687, output: 214, ..Default::default() }),
    ]);

    // Same-second atomic replace of `transcript.jsonl` with an extra step at the exact same timestamp counts only the new step.
    let mut lines: Vec<Value> = std::fs::read_to_string(&root_tp).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    lines.push(json!({"step_index":7,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-17T05:04:38Z","model":"gemini-4-carbon-high","input_tokens":500,"cache_read_tokens":20023,"output_tokens":90}));
    std::fs::remove_file(&root_tp).unwrap();
    file(d.path(), "brain/conv-root/.system_generated/logs/transcript.jsonl", &lines);
    let mut b2 = Batch::default();
    agy_scan(&root_tp, &mut seen_root, &mut b2);
    assert_eq!(b2.evs.len(), 1, "{:?}", b2.evs);
    assert_eq!(b2.evs[0].usage.as_ref().unwrap().1, Tokens { input: 500, cache_read: 20023, output: 90, ..Default::default() });
}

#[test]
fn agy_subagent_whose_messages_come_after_its_transcript_still_folds_into_its_root() {
    let d = tempfile::tempdir().unwrap();
    let tp = file(d.path(), "brain/conv-sub/.system_generated/logs/transcript.jsonl", &[
        json!({"step_index":0,"type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-17T04:59:50Z","model":"gemini-4-hydrogen-high","input_tokens":100,"output_tokens":10}),
    ]);
    let mut seen = Seen::default();
    let mut out = Batch::default();
    agy_scan(&tp, &mut seen, &mut out);
    // No `messages` directory yet: not known to be a subagent, and not remembered as a root either.
    assert_eq!(out.evs[0].session, "conv-sub");
    assert!(seen.x["parent"].is_null(), "{:?}", seen.x);

    let msg = d.path().join("brain/conv-sub/.system_generated/messages/m1.json");
    std::fs::create_dir_all(msg.parent().unwrap()).unwrap();
    std::fs::write(&msg, json!({"recipient":"conv-sub","sender":"conv-root","sourceMetadata":{"rootConversationId":"conv-root"}}).to_string()).unwrap();
    append(&tp, &(json!({"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-17T05:00:10Z","model":"gemini-4-hydrogen-high","input_tokens":200,"output_tokens":20}).to_string() + "\n"));
    let mut out = Batch::default();
    agy_scan(&tp, &mut seen, &mut out);
    assert_eq!((out.evs.len(), out.evs[0].session.as_str(), out.evs[0].sub), (1, "conv-root", true));
    assert_eq!(seen.x["parent"], "conv-root");

    // A root conversation with a `messages` directory and no parent in it is remembered as a root ("").
    let root_tp = file(d.path(), "brain/conv-root/.system_generated/logs/transcript.jsonl", &[
        json!({"step_index":0,"type":"USER_INPUT","status":"DONE","created_at":"2026-12-17T04:58:00Z","content":"<USER_REQUEST>\n查用量\n</USER_REQUEST>"}),
    ]);
    std::fs::create_dir_all(d.path().join("brain/conv-root/.system_generated/messages")).unwrap();
    let mut seen_root = Seen::default();
    agy_scan(&root_tp, &mut seen_root, &mut Batch::default());
    assert_eq!(seen_root.x["parent"], "");
}

#[test]
fn agy_history_legacy_and_annotation_fallback() {
    // Legacy agy directory without `brain/`: history lines without `conversationId` still group by `cwd@day`.
    let d = tempfile::tempdir().unwrap();
    file(d.path(), "history.jsonl", &[
        json!({"display":"装一下 chrome","timestamp":1796114252835u64,"workspace":"/w/cmd"}),
        json!({"display":"再装个 app","timestamp":1796115161555u64,"workspace":"/w/cmd","conversationId":"conv-1"}),
    ]);
    let mut b = Batch::default();
    agy_history(d.path(), &mut Seen::default(), &mut b);
    assert_eq!(b.evs.len(), 2);
    assert_eq!(b.evs[1].session, "conv-1");
    assert!(b.evs[0].session.starts_with("/w/cmd@"));

    // agy 1.5 single-turn session with `brain/` but no `conversationId` in `history.jsonl`, and `.pbtxt` title fallback.
    let d2 = tempfile::tempdir().unwrap();
    file(d2.path(), "brain/conv-15/.system_generated/logs/transcript.jsonl", &[
        json!({"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-12-02T03:26:14Z","content":"<USER_REQUEST>\n/model\n</USER_REQUEST>"}),
        json!({"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T03:26:15Z","model":"gemini-4-neon-high","input_tokens":9363,"cache_read_tokens":0,"output_tokens":124}),
    ]);
    let ann = d2.path().join("annotations/conv-15.pbtxt");
    std::fs::create_dir_all(ann.parent().unwrap()).unwrap();
    std::fs::write(&ann, "title:\"Rapp Cli 运行故障排查\"\n").unwrap();
    file(d2.path(), "history.jsonl", &[
        json!({"display":"/Users/bruce/task.md 请排查","timestamp":1796181974805u64,"workspace":"/w/rapp"}),
    ]);
    let mut b2 = Batch::default();
    agy_scan(&agy_files(d2.path())[0], &mut Seen::default(), &mut b2);
    agy_history(d2.path(), &mut Seen::default(), &mut b2);
    assert!(b2.evs.iter().all(|e| e.session == "conv-15"));
    assert!(b2.metas.iter().any(|(_, s, m)| s == "conv-15" && m.title.as_deref() == Some("Rapp Cli 运行故障排查")));
    assert!(b2.metas.iter().any(|(_, s, m)| s == "conv-15" && m.cwd.as_deref() == Some("/w/rapp")));
}

#[test]
fn window_lengths() {
    assert_eq!(kind_of_minutes(300), "5h");
    assert_eq!(kind_of_minutes(10080), "week");
    assert_eq!(kind_of_minutes(1440), "1d");
    assert_eq!(kind_of_minutes(90), "90m");
}

// ---- Work-time rules (spec 2026-12-18): a timer's turns are not work unless they run on ----

/// The work, in seconds, of the tasks the events make.
fn work_of(evs: &[Ev]) -> BTreeMap<String, i64> {
    let d = tempfile::tempdir().unwrap();
    let mut st = super::super::store::Store::load(d.path());
    for e in evs {
        st.apply(e);
    }
    st.tasks.iter().map(|(id, t)| (id.clone(), t.work_in(i64::MIN / 2, i64::MAX / 2))).collect()
}

/// "2026-12-01T10:MM:SSZ" from seconds after 10:00.
fn ten(s: i64) -> String {
    format!("2026-12-01T{:02}:{:02}:{:02}Z", 10 + s / 3600, s / 60 % 60, s % 60)
}

#[test]
fn claude_a_loop_every_five_minutes_is_not_work_and_a_person_s_turn_is() {
    let d = tempfile::tempdir().unwrap();
    let user = |at: i64, origin: &str, text: &str| json!({"type":"user","sessionId":"s1","timestamp":ten(at),"cwd":"/w/rapp","turnOrigin":origin,"message":{"role":"user","content":text}});
    let result = |at: i64| json!({"type":"user","sessionId":"s1","timestamp":ten(at),"cwd":"/w/rapp","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"ok"}]}});
    let mut lines = vec![];
    // A /loop every 5 minutes for an hour: each looks for 20 seconds and goes back to sleep.
    for i in 0..12 {
        let t = i * 300;
        lines.push(user(t, "scheduled", "每 5 分钟发版检查"));
        lines.push(claude_msg(&format!("w{i}"), &format!("rw{i}"), &ten(t + 10), 5));
        lines.push(result(t + 15));
        lines.push(claude_msg(&format!("x{i}"), &format!("rx{i}"), &ten(t + 20), 5));
    }
    // A tick that finds a release to cut runs on for 10 minutes, with a background task coming back in it.
    let t = 3600;
    lines.push(user(t, "scheduled", "每 5 分钟发版检查"));
    for k in 1..=10 {
        lines.push(claude_msg(&format!("r{k}"), &format!("rr{k}"), &ten(t + k * 60), 5));
    }
    lines.push(user(t + 610, "task_notification", "<task-notification>门禁跑完了</task-notification>"));
    lines.push(claude_msg("r11", "rr11", &ten(t + 620), 5));
    // Then a person asks something 2 minutes later: an ordinary turn, as before.
    lines.push(user(t + 740, "human", "发了吗"));
    lines.push(claude_msg("h1", "rh1", &ten(t + 760), 5));
    let p = file(d.path(), "projects/-w-rapp/s1.jsonl", &lines);
    let (mut seen, mut b) = (Seen::default(), Batch::default());
    claude_scan(&p, &mut seen, &mut b);
    assert!(b.evs.iter().take(48).all(|e| e.wake.is_some()), "{:?}", &b.evs[..4]);
    assert_eq!(b.evs.iter().filter(|e| e.wake == Some(1796119200 + 3600)).count(), 13, "the background task goes on with the timer's turn");
    assert_eq!(b.evs.last().unwrap().wake, None);
    // Only the long tick (10 min 20 s) and the person's turn (its two steps 20 s apart, at least a minute) are work.
    assert_eq!(work_of(&b.evs)["claude:s1"], 620 + 60);
    // A file read again from the start follows the turns the same way.
    let mut again = Seen { id: seen.id + 1, last_at: 0, ..Default::default() };
    let mut b2 = Batch::default();
    claude_scan(&p, &mut again, &mut b2);
    assert_eq!(b2.evs.iter().map(|e| e.wake).collect::<Vec<_>>(), b.evs.iter().map(|e| e.wake).collect::<Vec<_>>());
}

#[test]
fn claude_a_person_s_long_session_keeps_its_work() {
    let d = tempfile::tempdir().unwrap();
    let mut lines = vec![];
    // Three hours, a step every 4 minutes, one person's turns (some lines without turnOrigin, as older versions write).
    for i in 0..=45 {
        let t = i * 240;
        if i % 5 == 0 {
            let mut u = json!({"type":"user","sessionId":"s1","timestamp":ten(t),"cwd":"/w/rapp","message":{"role":"user","content":"接着改"}});
            if i % 10 == 0 {
                u["turnOrigin"] = json!("human");
            }
            lines.push(u);
        } else {
            lines.push(claude_msg(&format!("m{i}"), &format!("r{i}"), &ten(t), 5));
        }
    }
    let p = file(d.path(), "projects/-w-rapp/s1.jsonl", &lines);
    let (mut seen, mut b) = (Seen::default(), Batch::default());
    claude_scan(&p, &mut seen, &mut b);
    assert!(b.evs.iter().all(|e| e.wake.is_none()));
    assert_eq!(work_of(&b.evs)["claude:s1"], 45 * 240);
}

#[test]
fn codex_work_is_as_before() {
    let d = tempfile::tempdir().unwrap();
    let mut lines = vec![json!({"timestamp":ten(0),"type":"session_meta","payload":{"id":"00000000-0000-0000-0000-00000000000c","cwd":"/w/app"}})];
    for i in 0..=30 {
        lines.push(json!({"timestamp":ten(i * 290),"type":"response_item","payload":{"type":"message","role":if i % 6 == 0 {"user"} else {"assistant"},"content":[{"type":"input_text","text":"巡检：小弟做完了"}]}}));
    }
    // A step 6 minutes later stands alone.
    lines.push(json!({"timestamp":ten(30 * 290 + 360),"type":"response_item","payload":{"type":"message","role":"assistant","content":[]}}));
    let p = file(d.path(), "sessions/2026/12/01/rollout-2026-12-01T10-00-00-00000000-0000-0000-0000-00000000000c.jsonl", &lines);
    let (mut seen, mut b) = (Seen::default(), Batch::default());
    codex_scan(&p, &mut seen, &mut b);
    assert!(b.evs.iter().all(|e| e.wake.is_none()));
    assert_eq!(work_of(&b.evs)["codex:00000000-0000-0000-0000-00000000000c"], 30 * 290 + 60);
}

fn agy_step(i: i64, at: i64, ty: &str, content: &str) -> Value {
    let mut v = json!({"step_index":i.to_string(),"type":ty,"status":"DONE","created_at":ten(at),"content":content});
    if ty == "PLANNER_RESPONSE" {
        v["model"] = json!("gemini-4-neon-high");
        v["input_tokens"] = json!(10);
        v["output_tokens"] = json!(2);
    }
    v
}

fn agy_sys(sender: &str, content: &str) -> String {
    format!("The following is a <SYSTEM_MESSAGE> not actually sent by the user.\n\n<SYSTEM_MESSAGE>\n[Message] timestamp=2026-12-01T10:00:00Z sender={sender} priority=MESSAGE_PRIORITY_HIGH content={content}\n</SYSTEM_MESSAGE>")
}

#[test]
fn agy_a_schedule_every_five_minutes_is_not_work() {
    let d = tempfile::tempdir().unwrap();
    let mut steps = vec![agy_step(0, 0, "USER_INPUT", "<USER_REQUEST>\n开始监控发版\n</USER_REQUEST>"), agy_step(1, 30, "PLANNER_RESPONSE", "")];
    let mut i = 2;
    let mut push = |steps: &mut Vec<Value>, at: i64, ty: &str, c: &str| {
        steps.push(agy_step(i, at, ty, c));
        i += 1;
    };
    // 24 ticks 5 minutes apart: fetch, a background command coming back, "没有".
    for k in 1..=24 {
        let t = k * 300;
        push(&mut steps, t, "SYSTEM_MESSAGE", &agy_sys("conv-m/task-9", "自动发版巡检（每 5 分钟）：fetch origin"));
        push(&mut steps, t, "PLANNER_RESPONSE", "");
        push(&mut steps, t + 8, "SYSTEM_MESSAGE", &agy_sys("conv-m/task-10", "Task id \"conv-m/task-10\" finished with result:\nexit 0"));
        push(&mut steps, t + 12, "PLANNER_RESPONSE", "没有。");
    }
    // The system's idle notice is a timer too; "all finished" goes on with the turn before.
    push(&mut steps, 25 * 300, "SYSTEM_MESSAGE", &agy_sys("system", "[Notice] The conversation has been idle for 30m with background tasks still running."));
    push(&mut steps, 25 * 300 + 5, "PLANNER_RESPONSE", "");
    push(&mut steps, 25 * 300 + 9, "SYSTEM_MESSAGE", &agy_sys("system", "[Notice] All your subagents and background tasks have finished."));
    // The person comes back: an ordinary turn, which a note on its own command and a subagent reporting back do not
    // turn into a timer's.
    push(&mut steps, 26 * 300, "USER_INPUT", "<USER_REQUEST>\n有新版吗\n</USER_REQUEST>");
    push(&mut steps, 26 * 300 + 20, "SYSTEM_MESSAGE", &agy_sys("conv-m/task-11", "Background command is still running after 60s: cargo build"));
    push(&mut steps, 26 * 300 + 30, "SYSTEM_MESSAGE", &agy_sys("conv-sub", "已完成对仓库的勘察。"));
    push(&mut steps, 26 * 300 + 40, "PLANNER_RESPONSE", "");
    let p = file(d.path(), "brain/conv-m/.system_generated/logs/transcript.jsonl", &steps);
    let (mut seen, mut b) = (Seen::default(), Batch::default());
    agy_scan(&p, &mut seen, &mut b);
    let wakes: Vec<Option<i64>> = b.evs.iter().map(|e| e.wake.map(|w| w - 1796119200)).collect();
    assert_eq!(&wakes[..2], &[None, None]);
    assert_eq!(&wakes[2..6], &[Some(300); 4], "the command coming back goes on with the tick");
    assert_eq!(&wakes[98..101], &[Some(7500); 3]);
    assert_eq!(&wakes[101..], &[None; 4]);
    // The first turn (30 s) and the person's (40 s) count a minute each; the ticks count nothing.
    assert_eq!(work_of(&b.evs)["agy:conv-m"], 60 + 60);
    assert!(!agy_timed("plain text"));
}

#[test]
fn opencode_is_not_counted_so_it_has_no_work() {
    // Listed on the settings page only (§7.5): no adapter, no tasks, no work time to get wrong.
    assert!(LATER.iter().any(|(id, _)| *id == "opencode"));
    assert_eq!(Provider::of("opencode"), None);
    assert!(ALL.iter().all(|p| p.id() != "opencode"));
}
