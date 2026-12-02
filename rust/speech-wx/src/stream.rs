// Copied unchanged from voicekey (https://github.com/J3n5en/voicekey), crates/wtlocal/src/stream.rs at
// commit 65bb5cff8929b84e45b0dc31d04d105e7c36e64c. Copyright 2026 J3n5en. Licensed under the Apache License,
// Version 2.0 (licenses/voicekey-APACHE-2.0.txt).
// Changed (short-utterance design, docs/superpowers/specs/2026-12-02-rapp-wx-short-utterance-design.md): the stream
// keeps the audio while a whole-segment final is still possible, and that final decodes `edges::shape` of it;
// until the first block is committed, a partial decodes the same (voice-ready design §3.3,
// docs/superpowers/specs/2026-12-02-rapp-voice-ready-design.md).
//! 流式识别：说话中分块解码出中间结果（每块带前文/后文上下文重算，已定稿块不再变化）；
//! 结束时整段一次解码出定稿，整段更准；太长时注意力开销平方增长，改用已定稿块 + 尾部
use crate::edges;
use crate::fbank::{Fbank, DIM};
use crate::model::Model;
use std::sync::Arc;

/// 中间结果的前文、块长、后文（特征帧，10ms/帧）
const PREV: usize = 200;
const BLK: usize = 400;
const POST: usize = 100;
/// 每个解码窗口末尾补的静音帧：窗口在语音中途截断时，模型常整窗不出字，补静音后稳定
const PAD: usize = 50;
/// 整段解码的上限（特征帧）：20 秒内定稿等待约 0.5 秒，70 秒要近 4 秒
const WHOLE_MAX: usize = 2000;

pub struct Stream {
    m: Arc<Model>,
    fb: Fbank,
    feats: Vec<[f32; DIM]>,
    ids: Vec<u32>,
    s: usize,
    fresh: usize,
    /// 整段定稿要用的原始音频；超过整段上限后不再需要，清空
    pcm: Vec<i16>,
}

impl Stream {
    pub fn new(m: Arc<Model>) -> Self {
        Stream { m, fb: Fbank::new(), feats: Vec::new(), ids: Vec::new(), s: 0, fresh: 0, pcm: Vec::new() }
    }

    pub fn push(&mut self, pcm: &[i16]) {
        if self.feats.len() <= WHOLE_MAX {
            self.pcm.extend_from_slice(pcm);
        } else if !self.pcm.is_empty() {
            self.pcm = Vec::new();
        }
        let n = self.feats.len();
        self.fb.push(pcm, &mut self.feats);
        self.fresh += self.feats.len() - n;
        while self.feats.len() >= self.s + BLK + POST {
            self.commit();
        }
    }

    /// 距上次中间结果新增的特征帧数
    pub fn fresh(&self) -> usize {
        self.fresh
    }

    /// 解码 [s - prev, end) 并补 pad 帧静音，返回 s 之后的输出帧
    fn decode(&self, prev: usize, end: usize, pad: usize) -> Vec<u32> {
        let a = self.s.saturating_sub(prev);
        let mut x = self.feats[a..end].to_vec();
        x.resize(x.len() + pad, self.fb.silence());
        let out = self.m.forward(&x);
        out.get((self.s - a) / 5..).unwrap_or_default().to_vec()
    }

    fn commit(&mut self) {
        let mut ids = self.decode(PREV, self.s + BLK + POST, PAD);
        ids.truncate(BLK / 5);
        // 在块尾附近的连续 blank 处截断，避免字恰好落在块边界上被两边都丢掉
        if let Some(c) = (ids.len() / 2..ids.len()).rev().find(|&c| ids[c] == 0 && ids[c - 1] == 0) {
            ids.truncate(c);
        }
        self.s += ids.len() * 5;
        self.ids.extend(ids);
    }

    /// 中间结果：已定稿部分 + 尾部临时解码（前文减半以省算力）；去掉末尾标点，避免边说边打时句号反复增删
    pub fn partial(&mut self) -> String {
        self.fresh = 0;
        if self.s == 0 {
            // 还没有定稿块：和定稿一样解码 edges::shape 的音频，末尾照常补静音
            let mut fb = Fbank::new();
            let mut x = Vec::new();
            fb.push(&edges::shape(&self.pcm), &mut x);
            x.resize(x.len() + PAD, fb.silence());
            return tidy(&self.m.text(&self.m.forward(&x))).trim_end_matches(PUNCT).to_string();
        }
        let mut ids = self.ids.clone();
        if self.feats.len() > self.s {
            ids.extend(self.decode(PREV / 2, self.feats.len(), PAD));
        }
        tidy(&self.m.text(&ids)).trim_end_matches(PUNCT).to_string()
    }

    /// 整段定稿会用到的原始音频（超过整段上限后为空）
    pub fn audio(&self) -> &[i16] {
        &self.pcm
    }

    pub fn finish(mut self) -> String {
        if self.feats.len() <= WHOLE_MAX {
            // 从开口前一点开始重算特征：开头的静音会让短句认错（edges.rs）
            let pcm = edges::shape(&self.pcm);
            let mut fb = Fbank::new();
            let mut feats = Vec::new();
            fb.push(&pcm, &mut feats);
            return tidy(&self.m.text(&self.m.forward(&feats)));
        }
        if self.feats.len() > self.s {
            let tail = self.decode(PREV, self.feats.len(), PAD);
            self.ids.extend(tail);
        }
        tidy(&self.m.text(&self.ids))
    }
}

const PUNCT: &[char] = &['，', '。', '？', '！', '、', ',', '.', '?', '!'];

/// 开口前的底噪偶尔被识别成一个逗号；偶尔出现「，。」这样的连续标点，只留后一个
fn tidy(t: &str) -> String {
    let c: Vec<char> = t.trim_start_matches(PUNCT).chars().collect();
    c.iter().enumerate().filter(|&(i, ch)| !(PUNCT.contains(ch) && c.get(i + 1).is_some_and(|n| PUNCT.contains(n)))).map(|(_, ch)| ch).collect()
}
