//! Live documents (spec 2026-12-21-rapp-live-doc-design): the component, `doc_watch` between devices, and the phone's hub
//! that follows a document, all with a real service.
#![cfg(unix)]

mod common;
use common::res_rig::*;
use common::*;

use serde_json::{json, Value};
use std::time::Duration;

fn item(list: &Value) -> Value {
    list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap_or_else(|| panic!("no docs: {list}")).clone()
}

/// `docs` in the component list once `pred` takes it.
async fn wait_item(a: &Rig, pred: impl Fn(&Value) -> bool) -> Value {
    let end = tokio::time::Instant::now() + WAIT;
    loop {
        let it = item(&a.ipc(json!({"cmd":"components"})).await);
        if pred(&it) {
            return it;
        }
        assert!(tokio::time::Instant::now() < end, "never: {it}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn switch(a: &Rig, on: bool) {
    let r = a.ipc(json!({"cmd":"set_component","id":"docs","on":on})).await;
    assert_eq!(r["ok"], true, "{r}");
}

// ---- the component ----

#[tokio::test]
async fn off_by_default_and_leaves_no_trace() {
    let a = Rig::start_on(bins()).await;
    let list = a.ipc(json!({"cmd":"components"})).await;
    let it = item(&list);
    assert_eq!((&it["on"], &it["default"], &it["status"]), (&json!(false), &json!(false), &json!("off")), "{it}");
    assert_eq!((&it["name"], &it["name_code"], &it["desc_code"]), (&json!("实时文档"), &json!("comp_name_docs"), &json!("comp_desc_docs")));
    assert_eq!((&it["config_version"], &it["supported"]), (&json!(0), &json!(true)));
    assert_eq!(list["components"][0]["id"], "load", "the first one is still the load");
    assert!(!a.home.join("docs").exists());
}

#[tokio::test]
async fn switched_on_it_runs_and_still_makes_nothing() {
    let a = Rig::start_on(bins()).await;
    switch(&a, true).await;
    wait_item(&a, |it| it["status"] == "running").await;
    assert!(!a.home.join("docs").exists());
    let began = tokio::time::Instant::now();
    switch(&a, false).await;
    let it = wait_item(&a, |it| it["status"] == "off").await;
    assert_eq!(it["on"], false);
    assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
    assert!(!a.home.join("docs").exists());
}
