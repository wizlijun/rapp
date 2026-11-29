//! Portable tests for `settings.rs` (Plan F Task 1 Step 1).

use rapp_svc_windows::proto::Mode;
use rapp_svc_windows::settings::{may_claim, valid_sid, MemoryStore, Settings, Store};

#[test]
fn may_claim_table() {
    let base = Settings {
        owner: None,
        mode: Some(Mode::System),
        claim_until: Some(1_000),
        sas_policy_before: None,
        update_url: None,
    };

    // Inside the window and interactive -> ok.
    assert_eq!(may_claim(&base, 999, true), Ok(()));
    assert_eq!(may_claim(&base, 1_000, true), Ok(()));

    // Owner already set -> refused regardless of window.
    let owned = Settings { owner: Some("S-1-5-21-1-2-3-1001".into()), ..base.clone() };
    assert_eq!(may_claim(&owned, 500, true), Err("owner already set"));

    // Window passed or absent -> refused.
    assert_eq!(may_claim(&base, 1_001, true), Err("no claim window"));
    let no_win = Settings { claim_until: None, ..base.clone() };
    assert_eq!(may_claim(&no_win, 500, true), Err("no claim window"));
    let zero_win = Settings { claim_until: Some(0), ..base.clone() };
    assert_eq!(may_claim(&zero_win, 0, true), Err("no claim window"));

    // Not interactive -> refused.
    assert_eq!(may_claim(&base, 500, false), Err("not interactive"));
}

#[test]
fn valid_sid_table() {
    assert!(valid_sid("S-1-5-21-1-2-3-1001"));
    assert!(valid_sid("S-1-5-18"));
    assert!(valid_sid("S-1-5-32-544"));
    assert!(valid_sid("S-1-5-21-118860321-2265096972-1867715923-1008"));

    assert!(!valid_sid(""));
    assert!(!valid_sid("S-1-5-21-1-2-3-1001;rm"));
    assert!(!valid_sid("S-1-5-21-1-2-3-1001)"));
    assert!(!valid_sid("S-2-5-18"));
    assert!(!valid_sid("S-1-5"));
    assert!(!valid_sid("S-1-5-"));
    assert!(!valid_sid("S-1-5--18"));
    assert!(!valid_sid("alice"));

    // 200-char SID must be refused (> 184 chars).
    let long = format!("S-1-5-21-{}", "1234567890-".repeat(20));
    assert!(long.len() > 184);
    assert!(!valid_sid(&long));
}

#[test]
fn settings_round_trip() {
    let store = MemoryStore::default();
    assert_eq!(store.load(), Settings::default());

    let s = Settings {
        owner: Some("S-1-5-21-10-20-30-1001".into()),
        mode: Some(Mode::System),
        claim_until: Some(1_700_000_600),
        sas_policy_before: Some(Some(0)),
        update_url: Some("https://example.invalid/latest.json".into()),
    };
    store.save(&s).unwrap();
    assert_eq!(store.load(), s);

    let s2 = Settings { sas_policy_before: Some(None), ..s };
    store.save(&s2).unwrap();
    assert_eq!(store.load(), s2);
}
