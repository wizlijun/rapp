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
    /// The terminal it came from, when a program there sent it and that is known (step 3 spec §8.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term: Option<String>,
    /// The device it came from when that is another computer: the name this one knows it by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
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
        Row { n, rev: format!("r{n}"), prev: None, at: n * 1000, how: How::External, by: None, mid: None, bytes: 1, term: None, from: None }
    }

    #[test]
    fn a_line_is_as_in_the_spec() {
        let one = Row { n: 42, rev: "c0".into(), prev: Some("9f".into()), at: 5, how: How::External, by: None, mid: None, bytes: 7, term: None, from: None };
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

    #[test]
    fn term_and_from_are_written_only_when_known() {
        let one = Row { term: Some("rapp-3".into()), from: Some("MacBook Air".into()), how: How::Cli, by: Some("claude".into()), ..row(4) };
        assert_eq!(one.line(), "{\"n\":4,\"rev\":\"r4\",\"prev\":null,\"at\":4000,\"how\":\"cli\",\"by\":\"claude\",\"mid\":null,\"bytes\":1,\"term\":\"rapp-3\",\"from\":\"MacBook Air\"}\n");
        assert_eq!(parse(&one.line()), (vec![one], 0));
        // A line of step 2 has neither.
        let old = "{\"n\":42,\"rev\":\"c0\",\"prev\":\"9f\",\"at\":5,\"how\":\"app\",\"by\":\"iPhone\",\"mid\":\"m\",\"bytes\":7}\n";
        let (rows, bad) = parse(old);
        assert_eq!((rows[0].term.as_deref(), rows[0].from.as_deref(), bad), (None, None, 0));
        assert_eq!(rows[0].line(), old);
    }
}
