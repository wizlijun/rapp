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
fn agy_history_makes_tasks() {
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
    assert!(b.evs.iter().all(|e| e.usage.is_none()));
    // A conversation written since: activity then (the first look only notes it).
    std::fs::create_dir_all(d.path().join("conversations")).unwrap();
    std::fs::write(d.path().join("conversations/conv-1.db"), b"x").unwrap();
    let mut mt = BTreeMap::new();
    let mut b = Batch::default();
    agy_conversations(d.path(), &mut mt, &mut b);
    assert!(b.evs.is_empty());
    mt.insert("conv-1".into(), 0);
    agy_conversations(d.path(), &mut mt, &mut b);
    assert_eq!(b.evs.len(), 1);
}

#[test]
fn window_lengths() {
    assert_eq!(kind_of_minutes(300), "5h");
    assert_eq!(kind_of_minutes(10080), "week");
    assert_eq!(kind_of_minutes(1440), "1d");
    assert_eq!(kind_of_minutes(90), "90m");
}
