//! A Host's voice (onboard spec §3): the candidates the voice service made from a description, the one the owner picked,
//! the earlier picks. Pure: the WAV check and each step of the section. The section is kept by device in the document
//! `host-face` (`voices: {"<device>": voice}`), not on the card: a voice may come before any card, and a new draft does not
//! wash it away. The service keeps the recordings and checks who gave them.

use super::Fail;
use chrono::{DateTime, FixedOffset};
use serde_json::{json, Value};

/// The largest candidate, in bytes (spec R3.3: 2 MB).
pub const VOICE_MAX: usize = 2 << 20;
/// How many candidates in one round at most.
pub const VOICES_MAX: usize = 5;
/// How long a candidate may be, in seconds (spec R3.3).
pub const SECONDS: std::ops::RangeInclusive<f64> = 3.0..=15.0;
/// Where a backfilled voice came from (12-31): the voices the owner had locked in rapp-tts before the cards had any.
pub const BACKFILL_SOURCE: &str = "从 rapp-tts 原来的锁定补录";
/// The seven whose voices the owner locked in rapp-tts on 12-30 (WeChat): device, when, the message.
pub const BACKFILL: [(&str, &str, &str); 7] = [
    ("537063009", "2026-12-30T21:40:00+09:00", "wx-1798634098-915336"),
    ("250068177", "2026-12-30T21:40:00+09:00", "wx-1798634098-915336"),
    ("183996212", "2026-12-30T21:40:00+09:00", "wx-1798634098-915336"),
    ("297283213", "2026-12-30T21:50:00+09:00", "wx-1798634827-036936"),
    ("343758121", "2026-12-30T21:50:00+09:00", "wx-1798634827-036936"),
    ("462920235", "2026-12-30T21:50:00+09:00", "wx-1798634827-036936"),
    ("785642303", "2026-12-30T21:50:00+09:00", "wx-1798634827-036936"),
];
/// The backfill is shut from this hour on.
pub const BACKFILL_UNTIL: &str = "2027-01-15T00:00:00+09:00";

/// What a candidate is, read from its header.
#[derive(Debug, Clone, PartialEq)]
pub struct Wav {
    pub seconds: f64,
    pub sample_rate: u32,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// A candidate as the spec takes them (R3.3): a WAV of PCM, one channel, 16 bits, 3 to 15 seconds, at most 2 MB. One
/// line for people saying the first thing wrong.
pub fn wav_info(b: &[u8]) -> Result<Wav, String> {
    if b.len() > VOICE_MAX {
        return Err(format!("一段最多 2 MB：这段 {:.1} MB", b.len() as f64 / f64::from(1u32 << 20)));
    }
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("不是 WAV 文件".into());
    }
    let (mut fmt, mut data) = (None, None);
    let mut i = 12;
    while let (Some(id), Some(len)) = (b.get(i..i + 4), u32_at(b, i + 4)) {
        let body = i + 8;
        let len = len as usize;
        match id {
            b"fmt " => fmt = b.get(body..body + len.min(40)).filter(|f| f.len() >= 16),
            // A writer that streams may not know the length: what is there is the data.
            b"data" => data = Some(len.min(b.len() - body)),
            _ => {}
        }
        if data.is_some() && fmt.is_some() {
            break;
        }
        i = body.saturating_add(len).saturating_add(len & 1);
    }
    let Some(f) = fmt else { return Err("WAV 里没有 fmt 一节，读不出格式".into()) };
    let format = u16_at(f, 0).unwrap_or(0);
    // WAVE_FORMAT_EXTENSIBLE: the format is the first two bytes of the sub-format.
    let format = if format == 0xFFFE { u16_at(f, 24).unwrap_or(0) } else { format };
    let (channels, rate, bits) = (u16_at(f, 2).unwrap_or(0), u32_at(f, 4).unwrap_or(0), u16_at(f, 14).unwrap_or(0));
    if format != 1 {
        return Err("只收 PCM 编码的 WAV".into());
    }
    if channels != 1 {
        return Err(format!("只收单声道：这段是 {channels} 声道"));
    }
    if bits != 16 {
        return Err(format!("只收 16 位：这段是 {bits} 位"));
    }
    if rate == 0 {
        return Err("采样率是 0，读不出长短".into());
    }
    let Some(data) = data else { return Err("WAV 里没有 data 一节：没有声音".into()) };
    let seconds = data as f64 / (f64::from(rate) * 2.0);
    if !SECONDS.contains(&seconds) {
        return Err(format!("要 3 到 15 秒：现在 {seconds:.1} 秒"));
    }
    Ok(Wav { seconds, sample_rate: rate })
}

/// The voice of the Host on `device` in the document `host-face`.
pub fn voice_of(doc: &Value, device: &str) -> Option<Value> {
    doc["voices"].get(device).filter(|v| v.is_object()).cloned()
}

/// `v` put into `doc` as the voice of the Host on `device`; the cards and the other voices as they were.
pub fn put_voice(doc: &Value, device: &str, v: &Value) -> Value {
    let mut doc = if doc.is_object() { doc.clone() } else { json!({"v": 1}) };
    if !doc["cards"].is_object() {
        doc["cards"] = json!({});
    }
    if !doc["voices"].is_object() {
        doc["voices"] = json!({});
    }
    doc["voices"][device] = v.clone();
    doc
}

/// How far a voice is: `none`, `candidates` or `picked`.
pub fn status(v: Option<&Value>) -> &'static str {
    match v.and_then(|v| v["status"].as_str()) {
        Some("candidates") => "candidates",
        Some("picked") => "picked",
        _ => "none",
    }
}

fn said(s: &str, what: &str) -> Result<String, Fail> {
    match s.trim() {
        "" => Err(Fail::Usage(format!("要写{what}"))),
        t => Ok(t.to_string()),
    }
}

/// The version and history a new voice goes on from: a picked one goes into the history and the version moves on (spec
/// R3.5); one not picked from is dropped, the version kept.
fn carry(before: Option<&Value>) -> (Value, Vec<Value>) {
    let Some(b) = before else { return (json!(1), Vec::new()) };
    let version = b["version"].as_u64().unwrap_or(1);
    let mut history = b["history"].as_array().cloned().unwrap_or_default();
    if status(Some(b)) == "picked" && b["picked"].is_object() {
        history.push(json!({"version": version, "sha256": b["picked"]["sha256"], "at": b["picked"]["at"]}));
        return (json!(version + 1), history);
    }
    (json!(version), history)
}

/// Whether the time `t` is after the time `than` (both RFC 3339, compared as instants); no when either cannot be read.
fn after(t: &str, than: &Value) -> bool {
    let read = |v: &str| DateTime::parse_from_rfc3339(v).ok();
    matches!((read(t), than.as_str().and_then(read)), (Some(t), Some(than)) if t > than)
}

/// A new round of candidates by the device `me` (spec §4 `face voices`): each its sum, what its header says and the voice
/// service's `meta` (`made_by`, `closest`, `too_close`; empty when not given). The round before is dropped. A voice the
/// owner picked takes no new round (`voice_picked`) unless they asked for three more after the pick (`asked_again`, the
/// time in the onboarding record).
pub fn voices_into(before: Option<Value>, cands: &[(String, Wav, Value)], text: &str, desc: &str, me: &str, now: &str, asked_again: Option<&str>) -> Result<Value, Fail> {
    if !(1..=VOICES_MAX).contains(&cands.len()) {
        return Err(Fail::Usage(format!("一轮交 1 到 {VOICES_MAX} 段")));
    }
    if let Some(b) = before.as_ref().filter(|b| status(Some(b)) == "picked") {
        if !asked_again.is_some_and(|t| after(t, &b["picked"]["at"])) {
            return Err(Fail::Code("voice_picked"));
        }
    }
    let (text, desc) = (said(text, "参考句")?, said(desc, "声音描述")?);
    let (version, history) = carry(before.as_ref());
    let candidates: Vec<Value> = cands
        .iter()
        .enumerate()
        .map(|(n, (sha, w, meta))| {
            json!({"n": n + 1, "sha256": sha, "seconds": (w.seconds * 100.0).round() / 100.0, "sample_rate": w.sample_rate, "by": me,
                "made_by": meta["made_by"], "closest": meta["closest"], "too_close": meta["too_close"]})
        })
        .collect();
    Ok(json!({"status": "candidates", "version": version, "description": desc, "text": text, "candidates": candidates,
        "candidates_at": now, "candidates_by": me, "picked": null, "history": history}))
}

/// The owner picked candidate `n` (from 1): the voice is settled (spec R3.1). Again before a new round is a new pick.
pub fn pick_voice_into(mut v: Value, n: usize, now: &str) -> Result<Value, Fail> {
    if !matches!(status(Some(&v)), "candidates" | "picked") {
        return Err(Fail::Code("state"));
    }
    let count = v["candidates"].as_array().map_or(0, Vec::len);
    let Some(c) = n.checked_sub(1).and_then(|i| v["candidates"].get(i)) else { return Err(Fail::Usage(format!("只有 {count} 段候选"))) };
    v["picked"] = json!({"n": n, "sha256": c["sha256"], "at": now, "by": "owner"});
    v["status"] = json!("picked");
    Ok(v)
}

/// The voice the owner locked in rapp-tts before the cards had any, given once by the voice service's device `me` for one
/// of the seven (12-31): picked by the owner at the hour and in the message of [`BACKFILL`], no candidates. Refused for any
/// other device (`backfill_device`), from [`BACKFILL_UNTIL`] on (`backfill_closed`), and once the voice was ever settled: a
/// pick, one in the history, a version on (`backfill_done`).
#[allow(clippy::too_many_arguments)]
pub fn backfill_into(before: Option<Value>, sha: &str, w: &Wav, text: &str, desc: &str, device: &str, me: &str, now: DateTime<FixedOffset>, note: Option<&str>) -> Result<Value, Fail> {
    let Some((_, at, wx)) = BACKFILL.iter().find(|b| b.0 == device) else { return Err(Fail::Code("backfill_device")) };
    let until = DateTime::parse_from_rfc3339(BACKFILL_UNTIL).map_err(|_| Fail::Code("backfill_closed"))?;
    if now >= until {
        return Err(Fail::Code("backfill_closed"));
    }
    let settled = |b: &Value| b["picked"].is_object() || b["history"].as_array().is_some_and(|h| !h.is_empty()) || b["version"].as_u64().is_some_and(|v| v > 1);
    if before.as_ref().is_some_and(settled) {
        return Err(Fail::Code("backfill_done"));
    }
    let (text, desc) = (said(text, "参考句")?, said(desc, "声音描述")?);
    let version = before.as_ref().and_then(|b| b["version"].as_u64()).unwrap_or(1);
    let history = before.as_ref().and_then(|b| b["history"].as_array().cloned()).unwrap_or_default();
    let now = now.format("%Y-%m-%dT%H:%M:%S%:z").to_string();
    Ok(json!({"status": "picked", "version": version, "description": desc, "text": text, "candidates": [], "candidates_at": null, "candidates_by": null,
        "picked": {"n": null, "sha256": sha, "seconds": (w.seconds * 100.0).round() / 100.0, "sample_rate": w.sample_rate, "at": at, "by": "owner",
            "source": BACKFILL_SOURCE, "wx": wx, "note": note.map(str::trim).filter(|n| !n.is_empty()), "backfilled": {"by": me, "at": now}},
        "history": history}))
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A WAV of `seconds` of silence: `fmt` as given, with a `LIST` chunk before it to be walked past.
    pub(crate) fn wav(channels: u16, bits: u16, rate: u32, seconds: f64) -> Vec<u8> {
        let data = (f64::from(rate) * seconds) as usize * usize::from(channels) * usize::from(bits / 8);
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(b"WAVE");
        b.extend_from_slice(b"LIST");
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(b"abc\0");
        b.extend_from_slice(b"fmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * u32::from(channels) * u32::from(bits / 8)).to_le_bytes());
        b.extend_from_slice(&(channels * bits / 8).to_le_bytes());
        b.extend_from_slice(&bits.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data as u32).to_le_bytes());
        b.resize(b.len() + data, 0);
        let riff = (b.len() - 8) as u32;
        b[4..8].copy_from_slice(&riff.to_le_bytes());
        b
    }

    fn ok(b: &[u8]) -> Wav {
        wav_info(b).unwrap_or_else(|e| panic!("{e}"))
    }

    fn no(b: &[u8], why: &str) {
        let e = wav_info(b).unwrap_err();
        assert!(e.contains(why), "{e} / {why}");
    }

    #[test]
    fn wav_checks() {
        let w = ok(&wav(1, 16, 24000, 8.4));
        assert_eq!((w.sample_rate, (w.seconds * 10.0).round()), (24000, 84.0));
        assert_eq!(ok(&wav(1, 16, 24000, 3.0)).seconds, 3.0);
        assert_eq!(ok(&wav(1, 16, 16000, 15.0)).seconds, 15.0);
        no(&wav(2, 16, 24000, 8.0), "单声道");
        no(&wav(1, 8, 24000, 8.0), "16 位");
        no(&wav(1, 16, 24000, 2.1), "要 3 到 15 秒：现在 2.1 秒");
        no(&wav(1, 16, 24000, 16.0), "现在 16.0 秒");
        no(&wav(1, 16, 96000, 12.0), "2 MB");
        no(b"ID3\x03 not a wav at all", "不是 WAV");
        no(b"RIFF\0\0\0\0WAVE", "fmt");
        let mut float = wav(1, 16, 24000, 8.0);
        float[32..34].copy_from_slice(&3u16.to_le_bytes());
        no(&float, "PCM");
        let mut cut = wav(1, 16, 24000, 8.0);
        cut.truncate(60);
        no(&cut, "秒");
    }

    fn round_of(n: usize, by: &str) -> Vec<(String, Wav, Value)> {
        (1..=n)
            .map(|i| (format!("s{i}"), Wav { seconds: 8.4, sample_rate: 24000 }, if i == 1 { json!({"made_by": {"service": "rapp-tts", "seed": 7}, "closest": {"device": "785642303", "name": "小三", "similarity": 0.41}, "too_close": false}) } else { Value::Null }))
            .map(|c| (format!("{by}-{}", c.0), c.1, c.2))
            .collect()
    }

    const NOW: &str = "2026-12-31T10:00:00+09:00";
    const TEXT: &str = "你好，我是小静。今天的活我接了，做完第一时间告诉你。有拿不准的地方，我会先来问。";

    #[test]
    fn voice_rounds() {
        assert!(matches!(voices_into(None, &[], TEXT, "明亮的女声", "537063009", NOW, None), Err(Fail::Usage(_))), "none");
        assert!(matches!(voices_into(None, &round_of(6, "a"), TEXT, "明亮的女声", "537063009", NOW, None), Err(Fail::Usage(_))), "six");
        assert!(matches!(voices_into(None, &round_of(3, "a"), " ", "明亮的女声", "537063009", NOW, None), Err(Fail::Usage(_))), "no text");
        assert!(matches!(voices_into(None, &round_of(3, "a"), TEXT, "", "537063009", NOW, None), Err(Fail::Usage(_))), "no description");
        let v = voices_into(None, &round_of(3, "a"), TEXT, "明亮的女声", "537063009", NOW, None).unwrap();
        assert_eq!(status(Some(&v)), "candidates");
        assert_eq!(status(None), "none");
        assert_eq!((v["version"].clone(), v["candidates_at"].clone(), v["candidates_by"].clone()), (json!(1), json!(NOW), json!("537063009")));
        assert_eq!((v["text"].clone(), v["description"].clone(), v["picked"].clone()), (json!(TEXT), json!("明亮的女声"), Value::Null));
        let c = &v["candidates"];
        assert_eq!((c[0]["n"].clone(), c[2]["n"].clone(), c[1]["sha256"].clone(), c[1]["by"].clone()), (json!(1), json!(3), json!("a-s2"), json!("537063009")));
        assert_eq!((c[0]["seconds"].clone(), c[0]["sample_rate"].clone()), (json!(8.4), json!(24000)));
        assert_eq!((c[0]["made_by"]["seed"].clone(), c[0]["closest"]["name"].clone(), c[0]["too_close"].clone()), (json!(7), json!("小三"), json!(false)));
        assert!(c[1]["made_by"].is_null() && c[1]["closest"].is_null() && c[1]["too_close"].is_null(), "no meta: empty");

        let v = pick_voice_into(v, 2, NOW).unwrap();
        assert_eq!(status(Some(&v)), "picked");
        assert_eq!(v["picked"], json!({"n": 2, "sha256": "a-s2", "at": NOW, "by": "owner"}));
        // Picked: no new round until the owner asks again, after the pick.
        let later = "2027-01-02T09:00:00+09:00";
        assert_eq!(voices_into(Some(v.clone()), &round_of(3, "b"), TEXT, "低一点", "537063009", later, None).unwrap_err(), Fail::Code("voice_picked"));
        assert_eq!(voices_into(Some(v.clone()), &round_of(3, "b"), TEXT, "低一点", "537063009", later, Some("2026-12-31T09:00:00+09:00")).unwrap_err(), Fail::Code("voice_picked"), "asked before the pick");
        assert_eq!(voices_into(Some(v.clone()), &round_of(3, "b"), TEXT, "低一点", "537063009", later, Some(NOW)).unwrap_err(), Fail::Code("voice_picked"), "the same second is not after");
        assert_eq!(voices_into(Some(v.clone()), &round_of(3, "b"), TEXT, "低一点", "537063009", later, Some("not a time")).unwrap_err(), Fail::Code("voice_picked"));
        // The owner wants another voice: a new round, version 2, the first pick in the history.
        let v = voices_into(Some(v), &round_of(3, "b"), TEXT, "低一点", "537063009", later, Some("2026-12-31T01:00:01Z")).unwrap();
        assert_eq!((status(Some(&v)), v["version"].clone(), v["picked"].clone()), ("candidates", json!(2), Value::Null));
        assert_eq!(v["history"], json!([{"version": 1, "sha256": "a-s2", "at": NOW}]));
        assert_eq!(v["candidates"][0]["sha256"], "b-s1", "the first round is gone");
        // A round not picked from is dropped by the next: the same version, the history kept.
        let v = voices_into(Some(v), &round_of(1, "c"), TEXT, "再低一点", "537063009", later, None).unwrap();
        assert_eq!((v["version"].clone(), v["history"].as_array().unwrap().len(), v["candidates"].as_array().unwrap().len()), (json!(2), 1, 1));
        let v = pick_voice_into(v, 1, later).unwrap();
        let v = voices_into(Some(v), &round_of(2, "d"), TEXT, "换一个", "537063009", later, Some("2027-01-02T10:00:00+09:00")).unwrap();
        assert_eq!((v["version"].clone(), v["history"][1]["sha256"].clone()), (json!(3), json!("c-s1")));
    }

    #[test]
    fn pick_voice_needs_candidates() {
        assert_eq!(pick_voice_into(json!({}), 1, NOW).unwrap_err(), Fail::Code("state"));
        assert_eq!(pick_voice_into(json!({"status": "draft"}), 1, NOW).unwrap_err(), Fail::Code("state"));
        let v = voices_into(None, &round_of(3, "a"), TEXT, "明亮的女声", "537063009", NOW, None).unwrap();
        assert!(matches!(pick_voice_into(v.clone(), 0, NOW), Err(Fail::Usage(_))));
        assert!(matches!(pick_voice_into(v.clone(), 4, NOW), Err(Fail::Usage(_))));
        // Picked, the owner may pick another of the same round.
        let v = pick_voice_into(pick_voice_into(v, 1, NOW).unwrap(), 3, NOW).unwrap();
        assert_eq!(v["picked"]["n"], 3);
    }

    fn at(s: &str) -> chrono::DateTime<chrono::FixedOffset> {
        chrono::DateTime::parse_from_rfc3339(s).unwrap()
    }

    #[test]
    fn backfill_only_once_and_only_the_seven() {
        let w = Wav { seconds: 9.2, sample_rate: 24000 };
        let now = at("2026-12-31T12:00:00+09:00");
        let fill = |before: Option<Value>, device: &str, now| backfill_into(before, "ref", &w, TEXT, "沉稳的男声", device, "537063009", now, Some("和高桥 c1 相似 0.9877，东家定的"));
        assert_eq!(fill(None, "591813612", now).unwrap_err(), Fail::Code("backfill_device"), "an eighth");
        assert_eq!(fill(None, "", now).unwrap_err(), Fail::Code("backfill_device"));
        assert_eq!(fill(None, "785642303", at(BACKFILL_UNTIL)).unwrap_err(), Fail::Code("backfill_closed"), "closed from the hour itself");
        assert_eq!(fill(None, "785642303", at("2027-01-14T15:00:00Z")).unwrap_err(), Fail::Code("backfill_closed"), "the same hour, told in UTC");
        assert_eq!(fill(None, "785642303", at("2027-03-01T00:00:00+09:00")).unwrap_err(), Fail::Code("backfill_closed"));
        assert!(fill(None, "785642303", at("2027-01-14T23:59:59+09:00")).is_ok(), "the last second before");
        assert!(matches!(backfill_into(None, "ref", &w, "", "x", "785642303", "537063009", now, None), Err(Fail::Usage(_))), "no text");

        let v = fill(None, "785642303", now).unwrap();
        assert_eq!((status(Some(&v)), v["version"].clone(), v["candidates"].clone()), ("picked", json!(1), json!([])));
        assert_eq!((v["text"].clone(), v["description"].clone()), (json!(TEXT), json!("沉稳的男声")));
        let p = &v["picked"];
        assert_eq!((p["n"].clone(), p["sha256"].clone(), p["by"].clone(), p["source"].clone()), (Value::Null, json!("ref"), json!("owner"), json!("从 rapp-tts 原来的锁定补录")));
        assert_eq!((p["at"].clone(), p["wx"].clone(), p["note"].clone()), (json!("2026-12-30T21:50:00+09:00"), json!("wx-1798634827-036936"), json!("和高桥 c1 相似 0.9877，东家定的")));
        assert_eq!(p["backfilled"], json!({"by": "537063009", "at": "2026-12-31T12:00:00+09:00"}));
        assert_eq!(fill(Some(v), "785642303", now).unwrap_err(), Fail::Code("backfill_done"), "once");
        // A first round given but not picked from may still be filled.
        let open = json!({"status": "candidates", "version": 1, "picked": null, "history": [], "candidates": [{"n": 1}]});
        let v = fill(Some(open), "785642303", now).unwrap();
        assert_eq!((v["version"].clone(), v["history"].clone(), v["candidates"].clone()), (json!(1), json!([]), json!([])));
        // Once the voice was ever settled, never: a pick in the history, or a version on.
        let had = json!({"status": "candidates", "version": 2, "picked": null, "history": [{"version": 1, "sha256": "old", "at": "x"}], "candidates": [{"n": 1}]});
        assert_eq!(fill(Some(had), "785642303", now).unwrap_err(), Fail::Code("backfill_done"), "a pick before");
        let on = json!({"status": "candidates", "version": 2, "picked": null, "history": [], "candidates": [{"n": 1}]});
        assert_eq!(fill(Some(on), "785642303", now).unwrap_err(), Fail::Code("backfill_done"), "version 2");
        let hist = json!({"status": "candidates", "version": 1, "picked": null, "history": [{"version": 1, "sha256": "old", "at": "x"}]});
        assert_eq!(fill(Some(hist), "785642303", now).unwrap_err(), Fail::Code("backfill_done"), "a history");

        // The seven, each with the owner's time and message.
        let first = ["537063009", "250068177", "183996212"];
        let second = ["297283213", "343758121", "462920235", "785642303"];
        assert_eq!(BACKFILL.len(), 7);
        for d in first.iter().chain(&second) {
            let v = fill(None, d, now).unwrap();
            let (when, wx) = if first.contains(d) { ("2026-12-30T21:40:00+09:00", "wx-1798634098-915336") } else { ("2026-12-30T21:50:00+09:00", "wx-1798634827-036936") };
            assert_eq!((v["picked"]["at"].as_str(), v["picked"]["wx"].as_str()), (Some(when), Some(wx)), "{d}");
        }
        assert!(backfill_into(None, "ref", &w, TEXT, "x", "183996212", "537063009", now, None).unwrap()["picked"]["note"].is_null());
    }

    #[test]
    fn voices_by_device_in_the_document() {
        let doc = json!({"v": 1, "cards": {"hf-xiaobu22": {"id": "hf-xiaobu22"}}});
        assert_eq!(voice_of(&doc, "183996212"), None);
        let v = json!({"status": "picked", "version": 1});
        let doc2 = put_voice(&doc, "183996212", &v);
        assert_eq!(voice_of(&doc2, "183996212"), Some(v.clone()));
        assert_eq!(doc2["cards"], doc["cards"], "the cards kept");
        assert_eq!(voice_of(&put_voice(&json!(null), "1", &v), "1"), Some(v.clone()), "no document yet");
        assert_eq!(put_voice(&json!(null), "1", &v)["cards"], json!({}));
        assert_eq!(voice_of(&json!({"voices": {"1": 3}}), "1"), None, "not a voice");
    }
}
