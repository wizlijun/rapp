//! What of a Host's line a phone or tablet reads out (speak-clean): the round table there has no `rapp speak`, so before the
//! app asks its gateway for a line it asks here, and this answers with `rapp_net::spoken::clean`, the same code `rapp speak`
//! runs. `{"cmd":"speak_clean","text"}` answers `{"event":"speak_clean","text"}`: empty when nothing is left to read (nothing is said).
//! Nothing is kept or logged: these are the Host's words.

use serde_json::{json, Value};

pub(crate) fn command(v: &Value) -> Value {
    let text = v.get("text").and_then(Value::as_str).unwrap_or_default();
    json!({"event": "speak_clean", "text": rapp_net::spoken::clean(text)})
}

#[cfg(test)]
mod tests {
    use super::command;
    use serde_json::json;

    #[test]
    fn a_phone_gets_what_rapp_speak_would_say() {
        let v = json!({"cmd": "speak_clean", "text": "提交 223bedb16 好了（见 crew/x.md）"});
        assert_eq!(command(&v), json!({"event": "speak_clean", "text": "提交好了"}));
        assert_eq!(command(&json!({"cmd": "speak_clean", "text": "（全在括号里）"})), json!({"event": "speak_clean", "text": ""}));
        assert_eq!(command(&json!({"cmd": "speak_clean"})), json!({"event": "speak_clean", "text": ""}));
    }
}
