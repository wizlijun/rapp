//! The public relay's config (docker/relay/public/config.json, spec 2026-12-27 public relay §3.2) is
//! what the relay itself reads, with the values the spec gives.
use std::path::Path;

use rapp_relay::config::load;

#[test]
fn the_public_config_loads_with_the_spec_values() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docker/relay/public/config.json");
    let d = tempfile::tempdir().unwrap();
    std::fs::copy(&src, d.path().join("config.json")).unwrap();
    let c = load(d.path(), &|_| None).unwrap();
    let l = &c.limits;
    assert_eq!((l.max_tenants, l.max_devices_per_tenant, l.max_devices), (200, 10, 2000));
    assert_eq!((l.relay_bps_per_tenant, l.relay_bps_total), (1_500_000, 12_500_000));
    assert_eq!(l.relay_bytes_per_tenant_per_day, 10_000_000_000);
    assert_eq!(l.relay_max_secs, 12 * 3600);
    assert!(l.relay_tls_only);
    assert_eq!(c.metrics, Some("127.0.0.1:9116".parse().unwrap()));
    // The rest stays at the defaults a personal relay has.
    let d0 = rapp_relay::config::Config::default();
    assert_eq!((l.max_conns_per_ip, l.enroll_per_ip_per_min), (d0.limits.max_conns_per_ip, d0.limits.enroll_per_ip_per_min));
    assert_eq!(c.enroll, d0.enroll);
}
