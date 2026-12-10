//! `等你定.md`, read only: the lines `- [ ] …` (open) and `- [x] …` (answered), numbered as they come.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub n: usize,
    pub done: bool,
    pub text: String,
}

pub fn parse(text: &str) -> Vec<Item> {
    let mut out = Vec::new();
    for line in text.lines() {
        let done = if let Some(t) = line.strip_prefix("- [ ] ") {
            Some((false, t))
        } else {
            line.strip_prefix("- [x] ").or_else(|| line.strip_prefix("- [X] ")).map(|t| (true, t))
        };
        if let Some((done, t)) = done {
            out.push(Item { n: out.len() + 1, done, text: t.to_string() });
        }
    }
    out
}

/// New open ones, and ones answered since `old`. None before: nothing is new.
pub fn diff(old: Option<&[Item]>, items: &[Item]) -> (Vec<Item>, Vec<Item>) {
    let Some(old) = old else { return (Vec::new(), Vec::new()) };
    let was = |n: usize| old.iter().find(|i| i.n == n);
    let new = items.iter().filter(|i| !i.done && was(i.n).is_none()).cloned().collect();
    let answered = items.iter().filter(|i| i.done && was(i.n).is_some_and(|o| !o.done)).cloned().collect();
    (new, answered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_parse_and_answered() {
        let a = parse("# 等你定\n\n- [x] 一 答复：好\n- [ ] 二\n  - [ ] 缩进的不算\n- [] 坏的\n");
        assert_eq!(a, [Item { n: 1, done: true, text: "一 答复：好".into() }, Item { n: 2, done: false, text: "二".into() }]);
        assert_eq!(diff(None, &a), (vec![], vec![]));
        let b = parse("- [x] 一 答复：好\n- [X] 二 答复：行\n- [ ] 三\n");
        let (new, answered) = diff(Some(&a), &b);
        assert_eq!(new.iter().map(|i| i.n).collect::<Vec<_>>(), [3]);
        assert_eq!(answered.iter().map(|i| (i.n, i.text.as_str())).collect::<Vec<_>>(), [(2, "二 答复：行")]);
    }
}
