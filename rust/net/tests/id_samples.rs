//! The id rule is written twice (Rust here, Dart `isValidDeviceId`); both must agree with the same samples.

use rapp_net::crypto::is_valid_id;
use serde_json::Value;

#[test]
fn id_samples() {
    let v: Value = serde_json::from_str(include_str!("id_samples.json")).unwrap();
    for id in v["valid"].as_array().unwrap() {
        assert!(is_valid_id(id.as_str().unwrap()), "should be valid: {id}");
    }
    for id in v["invalid"].as_array().unwrap() {
        assert!(!is_valid_id(id.as_str().unwrap()), "should be invalid: {id}");
    }
}
