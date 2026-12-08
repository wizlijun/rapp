//! One recording: audio in, text as it grows.
use crate::fbank::{Fbank, BINS};
use crate::model::{Model, State};
use anyhow::Result;
use std::sync::Arc;

pub struct Stream {
    /// Before `model`, see [State].
    state: State,
    model: Arc<Model>,
    fbank: Fbank,
    /// Frames not yet passed by the encoder.
    features: Vec<f32>,
    /// Samples heard.
    heard: usize,
    /// The text last given by [Stream::partial].
    said: String,
}

impl Stream {
    pub fn new(model: Arc<Model>) -> Result<Stream> {
        let state = model.start()?;
        Ok(Stream {
            model,
            fbank: Fbank::default(),
            features: Vec::new(),
            state,
            heard: 0,
            said: String::new(),
        })
    }

    /// 16 kHz mono samples. Decodes every chunk they complete.
    pub fn push(&mut self, pcm: &[i16]) -> Result<()> {
        self.heard += pcm.len();
        self.fbank.push(pcm, &mut self.features);
        while self.features.len() >= self.model.window * BINS {
            self.model
                .run(&self.features[..self.model.window * BINS], &mut self.state)?;
            self.features.drain(..self.model.shift * BINS);
        }
        Ok(())
    }

    /// The text so far, when it has changed since the last call.
    pub fn partial(&mut self) -> Option<String> {
        let t = self.model.text(&self.state);
        if t == self.said {
            return None;
        }
        self.said.clone_from(&t);
        Some(t)
    }

    /// The whole text. The encoder only hears full windows and answers a little late, so quiet follows the
    /// recording until its last sample is a full window and [TAIL] behind.
    pub fn finish(mut self) -> Result<String> {
        if self.heard == 0 {
            return Ok(String::new());
        }
        let quiet = vec![0; TAIL + self.model.window * 160];
        self.push(&quiet)?;
        Ok(self.model.text(&self.state))
    }
}

/// 0.5 s.
const TAIL: usize = 8000;
