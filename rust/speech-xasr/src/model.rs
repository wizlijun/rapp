//! The three ONNX graphs of a streaming Zipformer2 transducer and its token table.
use anyhow::{bail, Context, Result};
use memmap2::Mmap;
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor, TensorElementType, TensorRef, ValueType};
use std::fs::File;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use crate::fbank::BINS;

/// The installed model ([install] makes the graphs from the download's).
const GRAPHS: [&str; 3] = ["encoder.ort", "decoder.ort", "joiner.ort"];
pub const TOKENS: &str = "tokens.txt";

const BLANK: i64 = 0;

/// Locates `onnxruntime.dll` on Windows: `ORT_DYLIB_PATH` when set, else beside the current executable.
#[cfg(windows)]
fn onnxruntime_path() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("ORT_DYLIB_PATH").filter(|v| !v.is_empty()) {
        return Some(std::path::PathBuf::from(p));
    }
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("onnxruntime.dll")))
}

/// Whether the ONNX Runtime shared library (on Windows) or statically linked engine (elsewhere) is available.
pub fn runtime_available() -> bool {
    #[cfg(windows)]
    {
        onnxruntime_path().is_some_and(|p| p.is_file())
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// One per process. Telemetry off: nothing about the audio or the app leaves the device.
fn env() -> Result<Environment> {
    static E: OnceLock<Environment> = OnceLock::new();
    if let Some(e) = E.get() {
        return Ok(e.clone());
    }
    #[cfg(windows)]
    let builder = {
        let dll = onnxruntime_path().context("cannot locate onnxruntime.dll")?;
        ort::init_from(&dll).with_context(|| format!("loading {}", dll.display()))?
    };
    #[cfg(not(windows))]
    let builder = ort::environment::init();
    let e = builder
        .with_name("rapp")
        .with_telemetry(false)
        .build()?;
    Ok(E.get_or_init(|| e).clone())
}

/// Turns the download's graphs into ONNX Runtime's own format, which can be used straight from the file.
pub fn install(graphs: [&Path; 3], dir: &Path) -> Result<()> {
    for (from, to) in graphs.into_iter().zip(GRAPHS) {
        let convert = |env: &Environment| -> ort::Result<()> {
            Session::builder(env)?
                // No layouts of one kind of CPU: the folder may move to another device with a backup.
                .with_optimization_level(GraphOptimizationLevel::Level2)?
                .with_config_entry("session.save_model_format", "ORT")?
                .with_optimized_model_path(dir.join(to))?
                // This session never runs, so no second copy of the weights: 680 MB at the peak instead of 840 (Mac).
                .with_prepacking(false)?
                .commit_from_file(from)?;
            Ok(())
        };
        convert(&env()?).with_context(|| format!("converting {}", from.display()))?;
    }
    Ok(())
}

/// A session over a mapped file. The weights stay in the file's pages, which the system can drop and read again:
/// 90 MB of the app's memory instead of 310 (measured on a Mac, encoder only).
struct Graph {
    /// Before `_file`: it reads from it until it is gone.
    session: Session,
    _file: Mmap,
}

impl Graph {
    fn open(path: &Path, threads: usize) -> Result<Graph> {
        let file = File::open(path).with_context(|| format!("no {}", path.display()))?;
        // SAFETY: nobody writes to an installed model: a new one is made beside it and renamed.
        let map = unsafe { Mmap::map(&file)? };
        let build = |env: &Environment| -> ort::Result<Session> {
            Session::builder(env)?
                .with_intra_threads(threads)?
                .with_inter_threads(1)?
                // Chunks come every few hundred ms: threads that spin in between only heat the phone.
                .with_intra_op_spinning(false)?
                // Packed weights are a second copy, in memory: faster, but this is fast enough.
                .with_prepacking(false)?
                .with_config_entry("session.use_ort_model_bytes_directly", "1")?
                .with_config_entry("session.use_ort_model_bytes_for_initializers", "1")?
                .commit_from_memory(&map)
        };
        Ok(Graph {
            session: build(&env()?).with_context(|| format!("loading {}", path.display()))?,
            _file: map,
        })
    }

    fn number(&self, key: &str) -> Result<usize> {
        self.session
            .metadata()?
            .custom(key)
            .and_then(|v| v.parse().ok())
            .filter(|&n| n > 0)
            .with_context(|| format!("the model has no {key}"))
    }
}

struct Graphs {
    encoder: Graph,
    decoder: Graph,
    joiner: Graph,
}

pub struct Model {
    graphs: Mutex<Graphs>,
    tokens: Vec<String>,
    /// Feature frames an encoder run takes, and how many it moves on by.
    pub window: usize,
    pub shift: usize,
    context: usize,
}

/// What the graphs carry from one chunk to the next. Goes before its [Model]: the values belong to the sessions.
pub struct State {
    encoder: Vec<DynValue>,
    /// The decoder's output for the tokens so far; only a new token changes it.
    decoder: Vec<f32>,
    /// The tokens so far, after the `context` ones it starts with.
    tokens: Vec<i64>,
}

impl Model {
    pub fn load(dir: &Path) -> Result<Model> {
        let encoder = Graph::open(&dir.join(GRAPHS[0]), 2)?;
        let decoder = Graph::open(&dir.join(GRAPHS[1]), 1)?;
        let joiner = Graph::open(&dir.join(GRAPHS[2]), 1)?;
        let window = encoder.number("T")?;
        let shift = encoder.number("decode_chunk_len")?;
        let context = decoder.number("context_size")?;
        let vocab = decoder.number("vocab_size")?;
        let tokens = tokens(&std::fs::read_to_string(dir.join(TOKENS))?)?;
        if tokens.len() != vocab {
            bail!("{} tokens for a vocabulary of {vocab}", tokens.len());
        }
        Ok(Model {
            graphs: Mutex::new(Graphs {
                encoder,
                decoder,
                joiner,
            }),
            tokens,
            window,
            shift,
            context,
        })
    }

    fn graphs(&self) -> std::sync::MutexGuard<'_, Graphs> {
        self.graphs.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn start(&self) -> Result<State> {
        let mut g = self.graphs();
        // Every input after the features is a state: zeros, batch 1.
        let encoder = g.encoder.session.inputs()[1..]
            .iter()
            .map(|i| {
                let ValueType::Tensor { ty, shape, .. } = i.dtype() else {
                    bail!("{} is not a tensor", i.name());
                };
                let shape: Vec<i64> = shape.iter().map(|&d| if d < 0 { 1 } else { d }).collect();
                let n = shape.iter().product::<i64>() as usize;
                Ok(match ty {
                    TensorElementType::Float32 => {
                        Tensor::from_array((shape, vec![0f32; n]))?.into_dyn()
                    }
                    TensorElementType::Int64 => {
                        Tensor::from_array((shape, vec![0i64; n]))?.into_dyn()
                    }
                    t => bail!("{} is {t:?}", i.name()),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        // As in training and sherpa-onnx: nothing (-1), then a blank.
        let mut tokens = vec![-1; self.context];
        tokens[self.context - 1] = BLANK;
        let decoder = predict(&mut g.decoder.session, &tokens)?;
        Ok(State {
            encoder,
            decoder,
            tokens,
        })
    }

    /// One encoder run over `window` frames, then greedy search over its output.
    pub fn run(&self, features: &[f32], state: &mut State) -> Result<()> {
        let mut g = self.graphs();
        let g = &mut *g;
        let x = TensorRef::from_array_view(([1, self.window, BINS], features))?;
        let mut inputs: Vec<SessionInputValue<'_>> = vec![x.into()];
        inputs.extend(state.encoder.iter().map(SessionInputValue::from));
        let names: Vec<String> = g
            .encoder
            .session
            .outputs()
            .iter()
            .map(|o| o.name().to_string())
            .collect();
        let mut out = g.encoder.session.run(inputs.as_slice())?;
        let heard = out.remove(&names[0]).context("no encoder output")?;
        let next = names[1..]
            .iter()
            .map(|n| out.remove(n).with_context(|| format!("no {n}")))
            .collect::<Result<Vec<_>>>()?;
        drop(out);
        drop(inputs);
        state.encoder = next;
        let (shape, heard) = heard.try_extract_tensor::<f32>()?;
        let dim = *shape.last().context("an empty encoder output")? as usize;
        for frame in heard.chunks_exact(dim) {
            let best = {
                let e = TensorRef::from_array_view(([1, dim], frame))?;
                let d = TensorRef::from_array_view(([1, state.decoder.len()], &state.decoder[..]))?;
                let inputs: [SessionInputValue<'_>; 2] = [e.into(), d.into()];
                let out = g.joiner.session.run(inputs)?;
                let (_, logits) = out[0].try_extract_tensor::<f32>()?;
                (0..logits.len())
                    .max_by(|&a, &b| logits[a].total_cmp(&logits[b]))
                    .unwrap_or(0) as i64
            };
            if best != BLANK {
                state.tokens.push(best);
                let tail = state.tokens.len() - self.context;
                state.decoder = predict(&mut g.decoder.session, &state.tokens[tail..])?;
            }
        }
        Ok(())
    }

    pub fn text(&self, state: &State) -> String {
        join(
            state.tokens[self.context..]
                .iter()
                .filter_map(|&t| self.tokens.get(t as usize))
                .map(String::as_str),
        )
    }
}

fn predict(decoder: &mut Session, context: &[i64]) -> Result<Vec<f32>> {
    let y = TensorRef::from_array_view(([1, context.len()], context))?;
    let inputs: [SessionInputValue<'_>; 1] = [y.into()];
    let out = decoder.run(inputs)?;
    Ok(out[0].try_extract_tensor::<f32>()?.1.to_vec())
}

/// `tokens.txt`: "token id" a line, ids from 0 in order.
fn tokens(file: &str) -> Result<Vec<String>> {
    file.lines()
        .filter(|l| !l.trim().is_empty())
        .enumerate()
        .map(|(n, l)| {
            let (t, id) = l.rsplit_once([' ', '\t']).context("a bad token line")?;
            if id.parse() != Ok(n) {
                bail!("token {n} is out of order: {l}");
            }
            // Special ones (<blk>, <sos/eos>, <unk>) have no text.
            let special = t.len() > 2 && t.starts_with('<') && t.ends_with('>');
            Ok(if special { String::new() } else { t.into() })
        })
        .collect()
}

/// Chinese characters and full-width punctuation: no spaces next to each other.
fn wide(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}

fn mark(c: char) -> bool {
    matches!(c, '，' | '。' | '！' | '？' | '、' | '：' | '；')
}

/// The tokens as text. "▁" starts a word, and every Chinese character and mark is a word: the space stays between
/// two Latin words and between Latin and Chinese, and goes everywhere else.
fn join<'a>(tokens: impl Iterator<Item = &'a str>) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in tokens.flat_map(str::chars) {
        if c == '▁' || c == ' ' {
            space = true;
            continue;
        }
        if let (true, Some(last)) = (space, out.chars().next_back()) {
            let tight = (wide(last) && wide(c))
                || mark(last)
                || mark(c)
                || matches!(c, ',' | '.' | '!' | '?' | ':' | ';');
            if !tight {
                out.push(' ');
            }
        }
        space = false;
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_chinese_tight_and_latin_spaced() {
        let t = |s: &str| join(s.split('|'));
        assert_eq!(t("▁帮|▁我|▁在|▁de|f|y|▁里"), "帮我在 defy 里");
        assert_eq!(t("▁V|er|cel|▁之|▁后|▁，|▁链|▁接"), "Vercel 之后，链接");
        assert_eq!(t("▁hello|▁world|▁.|▁OK"), "hello world. OK");
        assert_eq!(t("▁|▁好"), "好");
        assert_eq!(t(""), "");
    }

    #[test]
    fn reads_the_token_table() {
        assert_eq!(tokens("<blk> 0\n▁, 1\n▁槽 2\n").unwrap(), ["", "▁,", "▁槽"]);
        assert!(tokens("a 0\nb 2\n").is_err());
        assert!(tokens("a\n").is_err());
    }

    #[test]
    fn says_which_file_is_missing() {
        let d = tempfile::tempdir().unwrap();
        let why = format!("{:#}", Model::load(d.path()).err().unwrap());
        assert!(why.contains("encoder.ort"), "{why}");
    }
}
