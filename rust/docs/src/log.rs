//! The log of a document (`log.ndjson`): one line for each version, only ever added to.

use serde::{Deserialize, Serialize};

/// How a version came to be. So far only `External`: the file changed on its device, whoever changed it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum How {
    External,
    App,
    Cli,
    Restore,
    Merge,
}

/// One version of a document.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Which version it is, from 1; it only goes up.
    pub n: u64,
    /// [`crate::rev`] of its content.
    pub rev: String,
    /// The `rev` of the one before it.
    pub prev: Option<String>,
    /// When it was seen (Unix milliseconds).
    pub at: u64,
    pub how: How,
    /// Who made it, when that is known. It is never guessed.
    #[serde(default)]
    pub by: Option<String>,
    /// The id of the change that made it, when it came as one.
    #[serde(default)]
    pub mid: Option<String>,
    pub bytes: u64,
}

impl Row {
    /// Its line in the log, with the line end.
    pub fn line(&self) -> String {
        let mut s = serde_json::to_string(self).expect("plain fields");
        s.push('\n');
        s
    }
}

/// The good lines of a log, and how many bad ones were left out: a write that was cut off leaves half a line.
pub fn parse(text: &str) -> (Vec<Row>, usize) {
    let (mut rows, mut bad) = (vec![], 0);
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match serde_json::from_str(line) {
            Ok(r) => rows.push(r),
            Err(_) => bad += 1,
        }
    }
    (rows, bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(n: u64) -> Row {
        Row { n, rev: format!("r{n}"), prev: None, at: n * 1000, how: How::External, by: None, mid: None, bytes: 1 }
    }

    #[test]
    fn a_line_is_as_in_the_spec() {
        let one = Row { n: 42, rev: "c0".into(), prev: Some("9f".into()), at: 5, how: How::External, by: None, mid: None, bytes: 7 };
        assert_eq!(one.line(), "{\"n\":42,\"rev\":\"c0\",\"prev\":\"9f\",\"at\":5,\"how\":\"external\",\"by\":null,\"mid\":null,\"bytes\":7}\n");
        assert_eq!(parse(&one.line()), (vec![one], 0));
    }

    #[test]
    fn a_cut_last_line_is_dropped() {
        let text = format!("{}{}{}", row(1).line(), row(2).line(), &row(3).line()[..20]);
        assert_eq!(parse(&text), (vec![row(1), row(2)], 1));
    }

    #[test]
    fn a_bad_line_in_the_middle_is_dropped() {
        let text = format!("{}not json\n{}", row(1).line(), row(2).line());
        assert_eq!(parse(&text), (vec![row(1), row(2)], 1));
    }
}
