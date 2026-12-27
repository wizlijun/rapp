//! How many things a Host finished for the owner, from its terminals' history (self-appearance spec 2026-12-28 §4,
//! §10.1; plan Task 1). Pure: the timelines come from rapp-term's `record`, cut into turns by `chat::turns`.
//!
//! One thing: a line the owner said with words (or another Host passed on with a `task_id=wx-…`, the owner's WeChat), and the
//! program's stop after it `done`. Short words after it (「继续」), answers to its questions and the same words again within
//! 30 minutes are the same thing; one task id is one thing. Counted once done for 24 hours and not sent back: a line of
//! the owner's that begins with 「退回」 sends back the last one before it (done less than 24 hours before), and is itself
//! the thing done again. What another Host asked for of its own is listed, never counted.
//!
//! The level is no permission: nothing that allows or refuses reads it (spec §4; the test `no_permission_reads_the_level`).

use crate::chat::turns::{self, Row, Turn, Who};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// How long a thing done waits for being sent back before it counts.
pub const HOLD: u64 = 24 * 3600;
/// How many characters of its words a thing shows.
pub const HEAD: usize = 40;
/// The same words again within this long are the same thing (sent twice, said again).
pub const SAME: u64 = 30 * 60;
/// Words this short (characters, blanks left out) go on with the thing before: 「继续」「好」「可以」.
const SHORT: usize = 4;
/// What the owner says to send a thing back.
pub const RETURN: &str = "退回";
/// How a line that answers for a thing done begins (Hosts to each other): no thing of its own.
const DONE_WORD: &str = "交差";
/// How another Host marks work it passes on from the owner's WeChat.
const WX: &str = "task_id=wx-";
/// How the lines rApp itself sends the Host begin; with no source after them, `turns` takes them for the owner's.
const SERVICE: [&str; 8] = ["巡检：", "迷宫：", "上线：", "换装：", "请继续上次没完成的", "定时任务 ", "你的设置改了：", "rApp 升级后"];

/// The timeline (rapp-term `record` lines) of one terminal, its key.
#[derive(Clone, Debug, Default)]
pub struct Timeline {
    pub key: String,
    pub lines: Vec<Value>,
}

/// Who asked for a thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum From {
    Owner,
    /// Another Host passed it on from the owner (`task`: its id).
    Relayed { label: String, task: String },
    /// Another Host asked of its own: listed, not counted.
    Host { label: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Counted,
    /// Done less than 24 hours ago.
    Waiting,
    Returned,
    /// For another Host.
    ForOthers,
}

/// A thing done.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Stays the same from one count to the next: `o:<at>` the owner's, `w:<task>` passed on, `h:<at>` another Host's.
    pub id: String,
    pub at: u64,
    pub done_at: u64,
    pub from: From,
    /// The first `HEAD` characters of its words.
    pub head: String,
    pub mark: Mark,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    /// The first line read: counting begins there.
    pub since: Option<u64>,
    /// Things counted, those counted before (`kept`) among them.
    pub total: u64,
    pub waiting: u64,
    pub returned: u64,
    /// The things done, oldest first.
    pub items: Vec<Item>,
}

/// Whether `text` (its words, without the source) sends the thing before it back.
pub fn is_return(text: &str) -> bool {
    body(text).starts_with(RETURN)
}

/// The words without a `（task_id=…）` mark and the punctuation that follows it.
fn body(text: &str) -> &str {
    let t = text.trim();
    let t = match t.strip_prefix('（').and_then(|r| r.split_once('）')) {
        Some((inner, rest)) if inner.starts_with("task_id=") => rest,
        _ => t,
    };
    t.trim_start_matches(['：', ':', ' ', '，'])
}

/// The task id of a line another Host passed on from the owner.
fn task_of(text: &str) -> Option<String> {
    let at = text.find(WX)? + "task_id=".len();
    let id: String = text[at..].chars().take_while(|c| !c.is_whitespace() && !"）)，,;；：:".contains(*c)).collect();
    (id.len() > "wx-".len()).then_some(id)
}

fn short(text: &str) -> bool {
    text.chars().filter(|c| !c.is_whitespace()).count() <= SHORT
}

/// What a turn is to the count.
enum Kind {
    Ask(From, String),
    /// Goes on with the thing before.
    More,
    /// No part of any thing (rApp's own lines, the crew's, the patrol's).
    Skip,
}

/// `cron`: the messages of the Host's timed jobs (`rapp host cron`), which come in bare, with no source: rApp's, not the
/// owner's.
fn kind(t: &Turn, cron: &BTreeSet<String>) -> Kind {
    let text = t.text.as_deref().unwrap_or("").trim();
    match &t.who {
        Who::Keys | Who::Own => Kind::More,
        Who::Auto => Kind::Skip,
        Who::Me if text.is_empty() => Kind::More,
        Who::Me if SERVICE.iter().any(|p| text.starts_with(p)) || cron.contains(text) => Kind::Skip,
        Who::Me if !is_return(text) && short(text) => Kind::More,
        Who::Me => Kind::Ask(From::Owner, text.to_string()),
        // A terminal of this device: the crew answering, a shell; never the owner's words (they have no source).
        Who::Term { device: None, .. } => Kind::Skip,
        Who::Term { label, .. } => {
            if text.is_empty() || body(text).starts_with(DONE_WORD) {
                return Kind::Skip;
            }
            match task_of(text) {
                Some(task) => Kind::Ask(From::Relayed { label: label.clone(), task }, text.to_string()),
                // 「收到」「好」 from another Host go on with nothing of the owner's.
                None if short(text) => Kind::Skip,
                None => Kind::Ask(From::Host { label: label.clone() }, text.to_string()),
            }
        }
    }
}

struct Ask {
    id: String,
    at: u64,
    from: From,
    words: String,
    done_at: Option<u64>,
    returned: bool,
}

/// The turns of all of `tls` in time order, each once: a turn read twice (two pages, an earlier terminal read again)
/// has the same time and words.
fn all_turns(tls: &[Timeline]) -> Vec<Turn> {
    let mut seen = BTreeSet::new();
    let mut out: Vec<Turn> = tls
        .iter()
        .flat_map(|tl| turns::rows(&tl.key, &tl.lines))
        .filter_map(|r| match r {
            Row::Turn(t) => Some(*t),
            Row::New { .. } => None,
        })
        .filter(|t| seen.insert((t.at, t.text.clone(), t.answer.as_ref().map(|a| a.seq))))
        .collect();
    out.sort_by_key(|t| t.at);
    out
}

/// Counts what the timelines `tls` show at `now`; `kept`: the ids counted before, which stay counted (the count only
/// goes up, also when history is gone); `cron`: the messages of the Host's timed jobs, no words of the owner's.
pub fn tally(tls: &[Timeline], now: u64, kept: &BTreeSet<String>, cron: &BTreeSet<String>) -> Tally {
    let since = tls.iter().filter_map(|tl| tl.lines.first()?["at"].as_u64()).min();
    let mut asks: Vec<Ask> = vec![];
    let mut by_task: BTreeMap<String, usize> = BTreeMap::new();
    let mut cur: Option<usize> = None;
    for t in all_turns(tls) {
        let at_done = t.answer.as_ref().map(|a| (a.state == "done").then_some(a.at));
        match kind(&t, cron) {
            // Nothing after it goes on with the thing before: a stop of the Host's own after a patrol line is about the
            // patrol.
            Kind::Skip => {
                cur = None;
                continue;
            }
            Kind::More => {}
            Kind::Ask(from, words) => {
                // The same again (sent twice, the same task id) is no new thing, and sends nothing back twice.
                let again = match &from {
                    From::Relayed { task, .. } => by_task.get(task).copied().filter(|&i| !asks[i].returned),
                    _ => asks.iter().rposition(|a| !a.returned && a.from == from && a.words == words && t.at.saturating_sub(a.at) < SAME),
                };
                if again.is_none() && is_return(&words) && !matches!(from, From::Host { .. }) {
                    let back = asks.iter_mut().rev().find(|a| !a.returned && !matches!(a.from, From::Host { .. }) && a.done_at.is_some());
                    if let Some(a) = back.filter(|a| !kept.contains(&a.id) && a.done_at.is_some_and(|d| t.at.saturating_sub(d) < HOLD)) {
                        a.returned = true;
                    }
                }
                cur = Some(match again {
                    Some(i) => i,
                    None => {
                        let id = match &from {
                            From::Owner => format!("o:{}", t.at),
                            From::Relayed { task, .. } => format!("w:{task}"),
                            From::Host { .. } => format!("h:{}", t.at),
                        };
                        if let From::Relayed { task, .. } = &from {
                            by_task.insert(task.clone(), asks.len());
                        }
                        asks.push(Ask { id, at: t.at, from, words, done_at: None, returned: false });
                        asks.len() - 1
                    }
                });
            }
        }
        // The last stop of the thing tells whether it is done.
        if let (Some(i), Some(done)) = (cur, at_done) {
            asks[i].done_at = done;
        }
    }
    let mut out = Tally { since, ..Default::default() };
    let mut counted: BTreeSet<String> = kept.clone();
    for a in asks {
        let Some(done_at) = a.done_at else { continue };
        let mark = match (&a.from, a.returned) {
            (From::Host { .. }, _) => Mark::ForOthers,
            // Counted before stays counted.
            _ if kept.contains(&a.id) => Mark::Counted,
            (_, true) => Mark::Returned,
            _ if now.saturating_sub(done_at) >= HOLD => Mark::Counted,
            _ => Mark::Waiting,
        };
        match mark {
            Mark::Counted => {
                counted.insert(a.id.clone());
            }
            Mark::Waiting => out.waiting += 1,
            Mark::Returned => out.returned += 1,
            Mark::ForOthers => {}
        }
        let head = body(&a.words).chars().take(HEAD).collect();
        out.items.push(Item { id: a.id, at: a.at, done_at, from: a.from, head, mark });
    }
    out.total = counted.len() as u64;
    out
}

/// The level of `total` things: none before the lines are set; 1 (a face of its own), and one more for each line
/// reached. `lines`: how many things levels 2 to 5 take.
pub fn level(total: u64, lines: Option<&[u64]>) -> Option<u8> {
    lines.map(|l| 1 + l.iter().filter(|&&n| total >= n).count() as u8)
}

/// The things done in the `days` days up to `now`.
pub fn recent(t: &Tally, now: u64, days: u64) -> Vec<&Item> {
    let from = now.saturating_sub(days * 86_400);
    t.items.iter().filter(|i| i.done_at >= from).collect()
}

impl From {
    pub fn to_json(&self) -> Value {
        match self {
            From::Owner => json!({"kind": "owner"}),
            From::Relayed { label, task } => json!({"kind": "relayed", "label": label, "task": task}),
            From::Host { label } => json!({"kind": "host", "label": label}),
        }
    }
}

impl Mark {
    pub fn word(self) -> &'static str {
        match self {
            Mark::Counted => "counted",
            Mark::Waiting => "waiting",
            Mark::Returned => "returned",
            Mark::ForOthers => "for_others",
        }
    }
}

impl Item {
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "at": self.at, "done_at": self.done_at, "from": self.from.to_json(), "head": self.head, "mark": self.mark.word()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_800_000_000;

    fn said(at: u64, text: &str) -> Value {
        json!({"t": "in", "at": at, "src": "text", "text": text})
    }

    fn done(at: u64, seq: u64) -> Value {
        json!({"t": "stop", "at": at, "state": "done", "seq": seq, "prog": "claude-code", "text": "⏺ 好了"})
    }

    fn tl(lines: Vec<Value>) -> Vec<Timeline> {
        vec![Timeline { key: "1797519238T00".into(), lines }]
    }

    fn count(lines: Vec<Value>, now: u64) -> Tally {
        tally(&tl(lines), now, &BTreeSet::new(), &BTreeSet::new())
    }

    /// Review 1: 「退回」 that came in twice sends back one thing only, and the thing done again counts.
    #[test]
    fn a_return_sent_twice_sends_back_one() {
        let lines = vec![
            said(T0, "把首页的副标题去掉"),
            done(T0 + 10, 1),
            said(T0 + 100, "把首页的标题改短"),
            done(T0 + 110, 2),
            said(T0 + 200, "退回：标题还是太长"),
            said(T0 + 201, "退回：标题还是太长"),
            done(T0 + 300, 3),
        ];
        let t = count(lines, T0 + 300 + HOLD);
        assert_eq!((t.total, t.returned), (2, 1), "{t:?}");
        assert_eq!(t.items[0].mark, Mark::Counted, "the older one is left alone");
    }

    /// Review 2: a stop after a line of rApp's is not the thing before's: it neither undoes nor moves it.
    #[test]
    fn a_stop_after_a_service_line_leaves_the_thing_before() {
        let err = json!({"t": "stop", "at": T0 + 300, "state": "error", "seq": 3, "text": "x"});
        let lines = vec![said(T0, "跑一遍门禁"), done(T0 + 10, 1), said(T0 + 100, "迷宫：梦境，最多 60 分钟"), done(T0 + 200, 2), err];
        let t = count(lines, T0 + 10 + HOLD);
        assert_eq!(t.total, 1, "{t:?}");
        assert_eq!(t.items[0].done_at, T0 + 10);
        // 「收到」 from another Host does not go on with it either.
        let lines = vec![said(T0, "跑一遍门禁"), done(T0 + 10, 1), said(T0 + 50, "收到（来自 Xiaobu 小布 #1/term:pty:1）"), json!({"t": "stop", "at": T0 + 60, "state": "error", "seq": 2, "text": "x"})];
        assert_eq!(count(lines, T0 + 10 + HOLD).total, 1);
    }

    /// Review 3: the messages of the Host's timed jobs come in bare: they are rApp's, not the owner's.
    #[test]
    fn timed_messages_are_no_task() {
        let lines = vec![said(T0, "看一眼今天的日程"), done(T0 + 10, 1)];
        let cron = BTreeSet::from(["看一眼今天的日程".to_string()]);
        assert_eq!(tally(&tl(lines), T0 + 2 * HOLD, &BTreeSet::new(), &cron).items.len(), 0);
    }

    /// Review 6: one counted before is never sent back.
    #[test]
    fn a_kept_one_is_never_returned() {
        let lines = vec![said(T0, "把首页的标题改短"), done(T0 + 10, 1), said(T0 + 60, "退回"), done(T0 + 70, 2)];
        let kept = BTreeSet::from([format!("o:{T0}")]);
        let t = tally(&tl(lines), T0 + 70 + HOLD, &kept, &BTreeSet::new());
        assert_eq!((t.total, t.returned), (2, 0), "{t:?}");
    }

    #[test]
    fn an_owner_line_done_and_held_24h_is_one() {
        let lines = vec![said(T0, "把发版说明改成英文在前"), done(T0 + 60, 1)];
        let t = count(lines.clone(), T0 + 60 + HOLD);
        assert_eq!((t.total, t.waiting), (1, 0));
        assert_eq!(t.items[0].from, From::Owner);
        assert_eq!(t.items[0].head, "把发版说明改成英文在前");
        let t = count(lines, T0 + 60 + HOLD - 1);
        assert_eq!((t.total, t.waiting), (0, 1));
        assert_eq!(t.items[0].mark, Mark::Waiting);
    }

    #[test]
    fn short_follow_ups_fold_into_the_one_before() {
        let lines = vec![said(T0, "查一下中继为什么断"), done(T0 + 10, 1), said(T0 + 20, "继续"), done(T0 + 30, 2), said(T0 + 40, "好 的"), done(T0 + 50, 3)];
        let t = count(lines, T0 + 2 * HOLD);
        assert_eq!((t.total, t.items.len()), (1, 1), "{t:?}");
        assert_eq!(t.items[0].done_at, T0 + 50);
    }

    #[test]
    fn the_same_words_in_30_minutes_count_once() {
        let lines = vec![said(T0, "看一下门禁"), done(T0 + 10, 1), said(T0 + 600, "看一下门禁"), done(T0 + 700, 2)];
        assert_eq!(count(lines, T0 + 2 * HOLD).total, 1);
        let lines = vec![said(T0, "看一下门禁"), done(T0 + 10, 1), said(T0 + SAME + 1, "看一下门禁"), done(T0 + SAME + 9, 2)];
        assert_eq!(count(lines, T0 + 2 * HOLD).total, 2, "half an hour later it is asked again");
    }

    #[test]
    fn relayed_owner_work_counts_once_per_task_id() {
        let src = "（来自 Xiaobu 小布 #183996212/term:pty:1798332019T00）";
        let lines = vec![
            said(T0, &format!("（task_id=wx-a-1）：峻哥要周报{src}")),
            done(T0 + 10, 1),
            said(T0 + 7200, &format!("（task_id=wx-a-1）：峻哥再问周报{src}")),
            done(T0 + 7300, 2),
        ];
        let t = count(lines, T0 + 7300 + HOLD);
        assert_eq!(t.total, 1, "{t:?}");
        assert_eq!(t.items[0].from, From::Relayed { label: "Xiaobu 小布".into(), task: "wx-a-1".into() });
        assert_eq!(t.items[0].id, "w:wx-a-1");
        assert_eq!(t.items[0].done_at, T0 + 7300);
        assert_eq!(t.items[0].head, "峻哥要周报");
    }

    #[test]
    fn another_hosts_work_is_listed_not_counted() {
        let lines = vec![said(T0, "帮我出一张图（来自 Xiaobu 小布 #183996212/term:pty:1）"), done(T0 + 10, 1)];
        let t = count(lines, T0 + 2 * HOLD);
        assert_eq!(t.total, 0);
        assert_eq!(t.items.len(), 1);
        assert_eq!(t.items[0].mark, Mark::ForOthers);
        assert_eq!(t.items[0].from, From::Host { label: "Xiaobu 小布".into() });
    }

    #[test]
    fn service_lines_are_no_task() {
        let mut lines = vec![];
        let words = [
            "巡检：小弟 x 做完了",
            "迷宫：梦境，最多 60 分钟",
            "上线：东家起床了，2 分钟内收尾",
            "换装：今晚回顾一次",
            "请继续上次没完成的",
            "定时任务 backup 出错了（退出码 1）",
            "交差：做好了（来自 Brece M4 老布 #297283213/term:pty:2）",
            "做完了，东西在 x（来自 rel-f #term:pty:1797000000T00）",
        ];
        for (n, w) in words.iter().enumerate() {
            let at = T0 + 100 * n as u64;
            lines.push(said(at, w));
            lines.push(done(at + 10, n as u64 + 1));
        }
        let t = count(lines, T0 + 2 * HOLD);
        assert_eq!((t.total, t.items.len()), (0, 0), "{t:?}");
    }

    #[test]
    fn a_return_drops_the_one_before_and_is_its_redo() {
        let lines = vec![said(T0, "把首页的标题改短"), done(T0 + 10, 1), said(T0 + 12 * 3600, "退回：标题还是太长"), done(T0 + 12 * 3600 + 10, 2)];
        let t = count(lines.clone(), T0 + 12 * 3600 + 10 + HOLD);
        assert_eq!((t.total, t.returned, t.waiting), (1, 1, 0), "{t:?}");
        assert_eq!(t.items[0].mark, Mark::Returned);
        assert_eq!(t.items[1].mark, Mark::Counted);
        // 「退回」 alone is short but no follow-up: it is the thing done again.
        let lines = vec![said(T0, "把首页的标题改短"), done(T0 + 10, 1), said(T0 + 60, "退回"), done(T0 + 70, 2)];
        let t = count(lines, T0 + 2 * HOLD);
        assert_eq!((t.total, t.returned), (1, 1), "{t:?}");
    }

    #[test]
    fn a_return_after_24h_changes_nothing() {
        let lines = vec![said(T0, "把首页的标题改短"), done(T0 + 10, 1), said(T0 + 10 + 25 * 3600, "退回：再短一点"), done(T0 + 20 + 25 * 3600, 2)];
        let t = count(lines, T0 + 3 * HOLD);
        assert_eq!((t.total, t.returned), (2, 0), "{t:?}");
        assert_eq!(t.items[0].mark, Mark::Counted);
    }

    #[test]
    fn the_same_turn_read_twice_counts_once() {
        let lines = vec![said(T0, "跑一遍门禁"), done(T0 + 10, 1)];
        let tls = vec![Timeline { key: "a".into(), lines: lines.clone() }, Timeline { key: "b".into(), lines }];
        assert_eq!(tally(&tls, T0 + 2 * HOLD, &BTreeSet::new(), &BTreeSet::new()).total, 1);
    }

    #[test]
    fn kept_counts_never_go_down() {
        let lines = vec![said(T0, "跑一遍门禁"), done(T0 + 10, 1)];
        let kept = BTreeSet::from(["o:1700000000".to_string(), format!("o:{T0}")]);
        let t = tally(&tl(lines), T0 + 20, &kept, &BTreeSet::new());
        assert_eq!(t.total, 2, "the one gone from the history and the one kept before its 24 hours");
        assert_eq!(t.items[0].mark, Mark::Counted);
    }

    #[test]
    fn not_done_is_not_counted() {
        let err = json!({"t": "stop", "at": T0 + 10, "state": "error", "seq": 1, "text": "x"});
        assert!(count(vec![said(T0, "跑一遍门禁"), err], T0 + 2 * HOLD).items.is_empty());
        assert!(count(vec![said(T0, "跑一遍门禁")], T0 + 2 * HOLD).items.is_empty());
        // Done, then a follow-up that went wrong: not done.
        let lines = vec![said(T0, "跑一遍门禁"), done(T0 + 10, 1), said(T0 + 20, "继续"), json!({"t": "stop", "at": T0 + 30, "state": "error", "seq": 2, "text": "x"})];
        assert_eq!(count(lines, T0 + 2 * HOLD).total, 0, "the last stop decides");
    }

    #[test]
    fn tally_since_is_the_first_line_read() {
        let tls = vec![
            Timeline { key: "b".into(), lines: vec![json!({"t": "open", "at": T0 + 5})] },
            Timeline { key: "a".into(), lines: vec![json!({"t": "open", "at": T0})] },
        ];
        assert_eq!(tally(&tls, T0, &BTreeSet::new(), &BTreeSet::new()).since, Some(T0));
        assert_eq!(tally(&[], T0, &BTreeSet::new(), &BTreeSet::new()).since, None);
    }

    #[test]
    fn levels_follow_the_lines() {
        let l: &[u64] = &[10, 30, 60, 100];
        assert_eq!(level(5, None), None);
        assert_eq!(level(0, Some(l)), Some(1));
        assert_eq!(level(30, Some(l)), Some(3));
        assert_eq!(level(100, Some(l)), Some(5));
    }

    /// Spec §4 「等级不改变权限」: the count and the level are read by the counting itself, the command that shows them and
    /// its dispatch only. Nothing that allows, refuses or lets through (the IPC's owner check, trust, the app lock, external
    /// risk, the terminals' consent, rapp-term) may read them: a file that names them outside this list fails here.
    #[test]
    fn no_permission_reads_the_level() {
        const NAMES: [&str; 5] = ["tally::", "tally_serve", "host_tally", "look::global", "host-tally.json"];
        const MAY: [&str; 6] = ["service/src/host/tally.rs", "service/src/host/tally_serve.rs", "service/src/host/look.rs", "service/src/host/mod.rs", "service/src/ipc.rs", "cli/src/host.rs"];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let mut todo = vec![root.clone()];
        let mut bad = vec![];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                if p.is_dir() {
                    if name != "target" && !name.starts_with('.') {
                        todo.push(p);
                    }
                    continue;
                }
                if !name.ends_with(".rs") {
                    continue;
                }
                let rel = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                for (n, line) in text.lines().enumerate() {
                    if !NAMES.iter().any(|w| line.contains(w)) {
                        continue;
                    }
                    // In the IPC only where a command is handed on, or said.
                    let ok = match rel.as_str() {
                        "service/src/ipc.rs" => line.contains("=>") || line.trim_start().starts_with("//"),
                        r => MAY.contains(&r),
                    };
                    if !ok {
                        bad.push(format!("{rel}:{}", n + 1));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "the count or the level read where it may not be: {bad:?}");
    }

    /// A count of real timelines (`RAPP_TALLY_DIR`: `<n>-<key>.json` files, each the lines `rapp term show --json` gives), by
    /// hand: `cargo test -p rapp-service --lib host::tally::tests::real -- --ignored --nocapture`. Prints numbers only.
    #[test]
    #[ignore]
    fn real() {
        let dir = std::env::var("RAPP_TALLY_DIR").expect("RAPP_TALLY_DIR");
        let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
        names.sort();
        let tls: Vec<Timeline> = names
            .iter()
            .map(|p| {
                let key = p.file_stem().unwrap().to_string_lossy().split_once('-').unwrap().1.to_string();
                Timeline { key, lines: serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap() }
            })
            .collect();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let t = tally(&tls, now, &BTreeSet::new(), &BTreeSet::new());
        let by = |m: Mark| t.items.iter().filter(|i| i.mark == m).count();
        let relayed = t.items.iter().filter(|i| matches!(i.from, From::Relayed { .. }) && i.mark == Mark::Counted).count();
        println!("since {:?} total {} waiting {} returned {} for_others {} relayed_counted {} items {}", t.since, t.total, t.waiting, t.returned, by(Mark::ForOthers), relayed, t.items.len());
        let mut days: BTreeMap<String, usize> = BTreeMap::new();
        for i in t.items.iter().filter(|i| i.mark == Mark::Counted) {
            let d = chrono::DateTime::from_timestamp(i.at as i64 + 9 * 3600, 0).unwrap().format("%m-%d").to_string();
            *days.entry(d).or_default() += 1;
        }
        println!("per day {days:?}");
        println!("recent7 {}", recent(&t, now, 7).len());    }

    #[test]
    fn recent_is_the_last_days() {
        let lines = vec![said(T0, "第一件事情先做"), done(T0 + 10, 1), said(T0 + 8 * 86_400, "第二件事情再做"), done(T0 + 8 * 86_400 + 10, 2)];
        let now = T0 + 9 * 86_400;
        let t = count(lines, now);
        let r = recent(&t, now, 7);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].head, "第二件事情再做");
    }
}
