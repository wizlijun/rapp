//! Layered configuration: defaults <- `<data>/config.json` <- `RAPP_RELAY_*` environment.

use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Enroll {
    Open,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Debug,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AuditCfg {
    pub keep_days: u32,
    pub max_mb: u64,
    pub required: bool,
}

/// The highest `limits.max_streams` (see `load`).
pub const MAX_STREAMS: u32 = 2048;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Limits {
    pub max_conns: usize,
    pub max_conns_per_ip: usize,
    pub max_streams: u32,
    pub max_relayed_per_device: usize,
    /// All tenants together.
    pub max_devices: usize,
    /// One tenant (user).
    pub max_devices_per_tenant: usize,
    /// Tenants, pending ones included.
    pub max_tenants: usize,
    pub unenrolled_idle_secs: u64,
    pub enroll_per_ip_per_min: u32,
    pub max_line: usize,
    pub request_timeout_secs: u64,
    pub lock_after: u32,
    pub lock_max_secs: u64,
    pub connect_per_target_per_min: u32,
    /// `register`s per device (fingerprint): each may rewrite its tenant's device file.
    pub register_per_min: u32,
    /// 0 means unlimited.
    pub relay_bps_per_stream: u64,
    /// 0 means unlimited.
    pub relay_bps_total: u64,
    /// The longest one relayed stream may last, in seconds; 0 means unlimited (public relay spec §3.1).
    pub relay_max_secs: u64,
    /// One tenant's relayed streams together, bytes per second; 0 means unlimited.
    pub relay_bps_per_tenant: u64,
    /// What one tenant may relay in 24 hours, both directions together; 0 means unlimited.
    pub relay_bytes_per_tenant_per_day: u64,
    /// Relay only what has the shape of TLS records (public relay spec §3.1).
    pub relay_tls_only: bool,
}

/// An address range (`activate.allow`): `1.2.3.0/24`, `2001:db8::/32`, or one address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cidr {
    pub net: IpAddr,
    pub bits: u8,
}

impl Cidr {
    pub fn contains(&self, ip: IpAddr) -> bool {
        let ip = match ip {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
            v4 => v4,
        };
        match (self.net, ip) {
            (IpAddr::V4(n), IpAddr::V4(a)) => {
                let m = if self.bits == 0 { 0 } else { u32::MAX << (32 - u32::from(self.bits)) };
                u32::from(n) & m == u32::from(a) & m
            }
            (IpAddr::V6(n), IpAddr::V6(a)) => {
                let m = if self.bits == 0 { 0 } else { u128::MAX << (128 - u32::from(self.bits)) };
                u128::from(n) & m == u128::from(a) & m
            }
            _ => false,
        }
    }
}

impl FromStr for Cidr {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Cidr, String> {
        let s = s.trim();
        let (ip, bits) = match s.split_once('/') {
            Some((ip, b)) => (ip, Some(b)),
            None => (s, None),
        };
        let net: IpAddr = ip.parse().map_err(|_| format!("{s:?} is not an address range"))?;
        let max = if net.is_ipv4() { 32 } else { 128 };
        let bits = match bits {
            Some(b) => b.parse::<u8>().ok().filter(|b| *b <= max).ok_or_else(|| format!("{s:?} is not an address range"))?,
            None => max,
        };
        Ok(Cidr { net, bits })
    }
}

impl std::fmt::Display for Cidr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.net, self.bits)
    }
}

impl Serialize for Cidr {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Cidr {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Cidr, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

/// The activation entry (spec 2026-12-03 §8.6).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ActivateCfg {
    /// How long an activation link lasts (§8.5: set by the relay, not by the caller).
    pub ttl_hours: u32,
    /// Sources allowed to reach the activation entry; empty: anyone.
    pub allow: Vec<Cidr>,
}

impl Default for ActivateCfg {
    fn default() -> Self {
        ActivateCfg { ttl_hours: 24, allow: Vec::new() }
    }
}

fn ser_tcp<S: serde::Serializer>(v: &Option<SocketAddr>, s: S) -> std::result::Result<S::Ok, S::Error> {
    match v {
        Some(a) => s.collect_str(a),
        None => s.serialize_str("off"),
    }
}

fn parse_tcp(v: &str) -> Result<Option<SocketAddr>> {
    match v.trim() {
        "off" => Ok(None),
        a => Ok(Some(a.parse().map_err(|e| anyhow!("bad value {v:?}: {e}"))?)),
    }
}

/// `RAPP_RELAY_ADMIN`: the user id the data of a single-key relay moves to on the upgrade (§14.1).
pub fn parse_admin(v: &str) -> Result<String> {
    let v = v.trim();
    ensure!(crate::store::is_user_id(v), "RAPP_RELAY_ADMIN: expected 64 lowercase hex digits (rapprelay-admin hash <your email>), got {v:?}");
    Ok(v.to_string())
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Config {
    pub listen: SocketAddr,
    /// The TCP port for the activation entry and the TCP relay (§8.6); None: `off`.
    #[serde(serialize_with = "ser_tcp")]
    pub tcp: Option<SocketAddr>,
    /// The TCP relay on `tcp` (§8.9); off leaves only the activation entry there.
    pub tcp_relay: bool,
    pub activate: ActivateCfg,
    /// `RAPP_RELAY_ADMIN` (environment only).
    pub admin: Option<String>,
    pub enroll: Enroll,
    pub log: LogLevel,
    pub audit: AuditCfg,
    pub metrics: Option<SocketAddr>,
    pub limits: Limits,
}

impl Default for AuditCfg {
    fn default() -> Self {
        AuditCfg { keep_days: 180, max_mb: 256, required: false }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_conns: 4096,
            max_conns_per_ip: 16,
            max_streams: 128,
            max_relayed_per_device: 99,
            max_devices: 10000,
            max_devices_per_tenant: 64,
            max_tenants: 5000,
            unenrolled_idle_secs: 10,
            enroll_per_ip_per_min: 10,
            max_line: 8192,
            request_timeout_secs: 10,
            lock_after: 5,
            lock_max_secs: 300,
            connect_per_target_per_min: 60,
            register_per_min: 30,
            relay_bps_per_stream: 0,
            relay_bps_total: 0,
            relay_max_secs: 0,
            relay_bps_per_tenant: 0,
            relay_bytes_per_tenant_per_day: 0,
            relay_tls_only: false,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            listen: "0.0.0.0:22026".parse().unwrap(),
            tcp: Some("0.0.0.0:22026".parse().unwrap()),
            tcp_relay: true,
            activate: ActivateCfg::default(),
            admin: None,
            enroll: Enroll::Open,
            log: LogLevel::Info,
            audit: AuditCfg::default(),
            metrics: None,
            limits: Limits::default(),
        }
    }
}

/// File values are kept as raw JSON and converted one by one so errors can name the item.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileAudit {
    keep_days: Option<Value>,
    max_mb: Option<Value>,
    required: Option<Value>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileActivate {
    ttl_hours: Option<Value>,
    allow: Option<Value>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileLimits {
    max_conns: Option<Value>,
    max_conns_per_ip: Option<Value>,
    max_streams: Option<Value>,
    max_relayed_per_device: Option<Value>,
    max_devices: Option<Value>,
    max_devices_per_tenant: Option<Value>,
    max_tenants: Option<Value>,
    unenrolled_idle_secs: Option<Value>,
    enroll_per_ip_per_min: Option<Value>,
    max_line: Option<Value>,
    request_timeout_secs: Option<Value>,
    lock_after: Option<Value>,
    lock_max_secs: Option<Value>,
    connect_per_target_per_min: Option<Value>,
    register_per_min: Option<Value>,
    relay_bps_per_stream: Option<Value>,
    relay_bps_total: Option<Value>,
    relay_max_secs: Option<Value>,
    relay_bps_per_tenant: Option<Value>,
    relay_bytes_per_tenant_per_day: Option<Value>,
    relay_tls_only: Option<Value>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    listen: Option<Value>,
    tcp: Option<Value>,
    tcp_relay: Option<Value>,
    activate: Option<Value>,
    enroll: Option<Value>,
    log: Option<Value>,
    audit: Option<Value>,
    metrics: Option<Value>,
    limits: Option<Value>,
}

/// Convert one raw file value to `T`; the error names the item (e.g. `limits.max_conns`).
fn conv<T: DeserializeOwned>(v: Option<Value>, item: &str) -> Result<Option<T>> {
    v.map(|v| serde_json::from_value(v).map_err(|e| anyhow!("config file: {item}: bad value: {e}"))).transpose()
}

fn set<T>(dst: &mut T, v: Option<T>) {
    if let Some(v) = v {
        *dst = v;
    }
}

fn check_loopback(addr: SocketAddr, what: &str) -> Result<()> {
    if !addr.ip().is_loopback() {
        bail!("{what}: {addr} is not a loopback address");
    }
    Ok(())
}

type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Parse environment variable `name` if set; the error names the variable.
fn env_parse<T: FromStr>(env: Env, name: &str, out: &mut T) -> Result<()>
where
    T::Err: std::fmt::Display,
{
    if let Some(v) = env(name) {
        *out = v.trim().parse().map_err(|e| anyhow!("{name}: bad value {v:?}: {e}"))?;
    }
    Ok(())
}

fn env_enum<T: Copy>(env: Env, name: &str, choices: &[(&str, T)], out: &mut T) -> Result<()> {
    if let Some(v) = env(name) {
        let v = v.trim();
        match choices.iter().find(|(k, _)| *k == v) {
            Some((_, t)) => *out = *t,
            None => {
                let all: Vec<&str> = choices.iter().map(|(k, _)| *k).collect();
                bail!("{name}: bad value {v:?}, expected one of {}", all.join(", "));
            }
        }
    }
    Ok(())
}

pub fn load(data: &Path, env: &dyn Fn(&str) -> Option<String>) -> Result<Config> {
    let mut c = Config::default();

    // File layer.
    let path = data.join("config.json");
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let f: FileConfig =
                serde_json::from_str(&text).with_context(|| format!("config file {}", path.display()))?;
            set(&mut c.listen, conv(f.listen, "listen")?);
            set(&mut c.enroll, conv(f.enroll, "enroll")?);
            set(&mut c.log, conv(f.log, "log")?);
            if let Some(t) = conv::<String>(f.tcp, "tcp")? {
                c.tcp = parse_tcp(&t).map_err(|e| anyhow!("config file: tcp: {e}"))?;
            }
            set(&mut c.tcp_relay, conv(f.tcp_relay, "tcp_relay")?);
            if let Some(a) = conv::<FileActivate>(f.activate, "activate")? {
                set(&mut c.activate.ttl_hours, conv(a.ttl_hours, "activate.ttl_hours")?);
                set(&mut c.activate.allow, conv(a.allow, "activate.allow")?);
            }
            if let Some(m) = conv::<SocketAddr>(f.metrics, "metrics")? {
                check_loopback(m, "config file: metrics")?;
                c.metrics = Some(m);
            }
            if let Some(a) = conv::<FileAudit>(f.audit, "audit")? {
                set(&mut c.audit.keep_days, conv(a.keep_days, "audit.keep_days")?);
                set(&mut c.audit.max_mb, conv(a.max_mb, "audit.max_mb")?);
                set(&mut c.audit.required, conv(a.required, "audit.required")?);
            }
            if let Some(l) = conv::<FileLimits>(f.limits, "limits")? {
                macro_rules! file_limits {
                    ($($f:ident),* $(,)?) => {$(
                        set(&mut c.limits.$f, conv(l.$f, concat!("limits.", stringify!($f)))?);
                    )*};
                }
                file_limits!(
                    max_conns,
                    max_conns_per_ip,
                    max_streams,
                    max_relayed_per_device,
                    max_devices,
                    max_devices_per_tenant,
                    max_tenants,
                    unenrolled_idle_secs,
                    enroll_per_ip_per_min,
                    max_line,
                    request_timeout_secs,
                    lock_after,
                    lock_max_secs,
                    connect_per_target_per_min,
                    register_per_min,
                    relay_bps_per_stream,
                    relay_bps_total,
                    relay_max_secs,
                    relay_bps_per_tenant,
                    relay_bytes_per_tenant_per_day,
                    relay_tls_only,
                );
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    }

    // Environment layer.
    env_parse(env, "RAPP_RELAY_LISTEN", &mut c.listen)?;
    env_enum(env, "RAPP_RELAY_ENROLL", &[("open", Enroll::Open), ("closed", Enroll::Closed)], &mut c.enroll)?;
    if let Some(v) = env("RAPP_RELAY_TCP") {
        c.tcp = parse_tcp(&v).map_err(|e| anyhow!("RAPP_RELAY_TCP: {e}"))?;
    }
    let onoff = [("on", true), ("off", false), ("true", true), ("false", false), ("1", true), ("0", false)];
    env_enum(env, "RAPP_RELAY_TCP_RELAY", &onoff, &mut c.tcp_relay)?;
    env_parse(env, "RAPP_RELAY_ACTIVATE_TTL_HOURS", &mut c.activate.ttl_hours)?;
    if let Some(v) = env("RAPP_RELAY_ACTIVATE_ALLOW") {
        c.activate.allow = v
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.parse().map_err(|e| anyhow!("RAPP_RELAY_ACTIVATE_ALLOW: {e}")))
            .collect::<Result<_>>()?;
    }
    if let Some(v) = env("RAPP_RELAY_ADMIN").filter(|v| !v.trim().is_empty()) {
        c.admin = Some(parse_admin(&v)?);
    }
    env_enum(env, "RAPP_RELAY_LOG", &[("info", LogLevel::Info), ("debug", LogLevel::Debug)], &mut c.log)?;
    env_parse(env, "RAPP_RELAY_AUDIT_KEEP_DAYS", &mut c.audit.keep_days)?;
    env_parse(env, "RAPP_RELAY_AUDIT_MAX_MB", &mut c.audit.max_mb)?;
    let bools = [("true", true), ("false", false), ("1", true), ("0", false)];
    env_enum(env, "RAPP_RELAY_AUDIT_REQUIRED", &bools, &mut c.audit.required)?;
    if let Some(v) = env("RAPP_RELAY_METRICS") {
        let m: SocketAddr = v.trim().parse().map_err(|e| anyhow!("RAPP_RELAY_METRICS: bad value {v:?}: {e}"))?;
        check_loopback(m, "RAPP_RELAY_METRICS")?;
        c.metrics = Some(m);
    }
    macro_rules! limits_env {
        ($($f:ident),* $(,)?) => {$(
            env_parse(env, &concat!("RAPP_RELAY_LIMIT_", stringify!($f)).to_uppercase(), &mut c.limits.$f)?;
        )*};
    }
    limits_env!(
        max_conns,
        max_conns_per_ip,
        max_streams,
        max_relayed_per_device,
        max_devices,
        max_devices_per_tenant,
        max_tenants,
        unenrolled_idle_secs,
        enroll_per_ip_per_min,
        max_line,
        request_timeout_secs,
        lock_after,
        lock_max_secs,
        connect_per_target_per_min,
        register_per_min,
        relay_bps_per_stream,
        relay_bps_total,
        relay_max_secs,
        relay_bps_per_tenant,
        relay_bytes_per_tenant_per_day,
        relay_tls_only,
    );
    check_positive(&c.limits)?;
    // The TCP relay gives yamux twice as many streams, at 256 KiB of window each, and yamux asserts
    // that they fit in its 1 GiB connection window: past this the first TCP handshake would abort.
    ensure!(c.limits.max_streams <= MAX_STREAMS, "limits.max_streams: must be at most {MAX_STREAMS}");
    ensure!((1..=720).contains(&c.activate.ttl_hours), "activate.ttl_hours: must be 1 to 720");
    Ok(c)
}

/// Refuses a limit of 0 where 0 would silently refuse everything (0 means "off" only for
/// `lock_after`, `lock_max_secs`, the `relay_bps_*`, `relay_max_secs` and `relay_bytes_per_tenant_per_day`).
fn check_positive(l: &Limits) -> Result<()> {
    let items: [(&str, u64); 12] = [
        ("max_conns", l.max_conns as u64),
        ("max_conns_per_ip", l.max_conns_per_ip as u64),
        ("max_streams", l.max_streams.into()),
        ("max_relayed_per_device", l.max_relayed_per_device as u64),
        ("max_devices_per_tenant", l.max_devices_per_tenant as u64),
        ("max_tenants", l.max_tenants as u64),
        ("unenrolled_idle_secs", l.unenrolled_idle_secs),
        ("enroll_per_ip_per_min", l.enroll_per_ip_per_min.into()),
        ("max_line", l.max_line as u64),
        ("request_timeout_secs", l.request_timeout_secs),
        ("connect_per_target_per_min", l.connect_per_target_per_min.into()),
        ("register_per_min", l.register_per_min.into()),
    ];
    for (name, v) in items {
        ensure!(v >= 1, "limits.{name}: must be at least 1");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn env_of<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn defaults_without_file_or_env() {
        let d = tempdir().unwrap();
        let c = load(d.path(), &|_| None).unwrap();
        assert_eq!(c, Config::default());
        assert_eq!(c.listen.to_string(), "0.0.0.0:22026");
        assert_eq!(c.limits.max_streams, 128);
        assert_eq!(c.audit.keep_days, 180);
        let l = &c.limits;
        assert_eq!((l.max_conns, l.max_conns_per_ip, l.max_relayed_per_device, l.max_devices), (4096, 16, 99, 10000));
        assert_eq!((l.max_devices_per_tenant, l.max_tenants), (64, 5000));
        assert_eq!(c.tcp, Some("0.0.0.0:22026".parse().unwrap()));
        assert!(c.tcp_relay);
        assert_eq!((c.activate.ttl_hours, c.activate.allow.len(), c.admin.as_deref()), (24, 0, None));
        assert_eq!(
            (l.unenrolled_idle_secs, l.enroll_per_ip_per_min, l.max_line, l.request_timeout_secs),
            (10, 10, 8192, 10)
        );
        assert_eq!(
            (l.lock_after, l.lock_max_secs, l.connect_per_target_per_min, l.relay_bps_per_stream, l.relay_bps_total),
            (5, 300, 60, 0, 0)
        );
        assert_eq!(l.register_per_min, 30);
    }

    #[test]
    fn public_relay_limits_are_off_by_default_and_load_from_file_and_env() {
        let d = tempdir().unwrap();
        let l = load(d.path(), &|_| None).unwrap().limits;
        assert_eq!((l.relay_max_secs, l.relay_bps_per_tenant, l.relay_bytes_per_tenant_per_day), (0, 0, 0));
        assert!(!l.relay_tls_only);
        std::fs::write(
            d.path().join("config.json"),
            r#"{"limits":{"relay_max_secs":60,"relay_bps_per_tenant":1000,"relay_bytes_per_tenant_per_day":5000,"relay_tls_only":true}}"#,
        )
        .unwrap();
        let l = load(d.path(), &|_| None).unwrap().limits;
        assert_eq!((l.relay_max_secs, l.relay_bps_per_tenant, l.relay_bytes_per_tenant_per_day), (60, 1000, 5000));
        assert!(l.relay_tls_only);
        let env = env_of(&[
            ("RAPP_RELAY_LIMIT_RELAY_MAX_SECS", "0"),
            ("RAPP_RELAY_LIMIT_RELAY_BPS_PER_TENANT", "0"),
            ("RAPP_RELAY_LIMIT_RELAY_BYTES_PER_TENANT_PER_DAY", "0"),
            ("RAPP_RELAY_LIMIT_RELAY_TLS_ONLY", "false"),
        ]);
        let l = load(d.path(), &env).unwrap().limits;
        assert_eq!((l.relay_max_secs, l.relay_bps_per_tenant, l.relay_bytes_per_tenant_per_day), (0, 0, 0));
        assert!(!l.relay_tls_only);
        let err = load(d.path(), &env_of(&[("RAPP_RELAY_LIMIT_RELAY_TLS_ONLY", "yes")])).unwrap_err();
        assert!(err.to_string().contains("RAPP_RELAY_LIMIT_RELAY_TLS_ONLY"), "{err}");
    }

    #[test]
    fn max_streams_past_what_yamux_takes_is_rejected() {
        let d = tempdir().unwrap();
        let at = |n: &str| load(d.path(), &env_of(&[("RAPP_RELAY_LIMIT_MAX_STREAMS", n)]));
        assert_eq!(at("2048").unwrap().limits.max_streams, MAX_STREAMS);
        let err = at("2049").unwrap_err();
        assert!(err.to_string().contains("limits.max_streams"), "{err}");
    }

    #[test]
    fn env_overrides_file_overrides_default() {
        let d = tempdir().unwrap();
        std::fs::write(d.path().join("config.json"), r#"{"listen":"0.0.0.0:1","audit":{"keep_days":7}}"#).unwrap();
        let c = load(d.path(), &env_of(&[("RAPP_RELAY_LISTEN", "0.0.0.0:2")])).unwrap();
        assert_eq!(c.listen.port(), 2);
        assert_eq!(c.audit.keep_days, 7);
        assert_eq!(c.audit.max_mb, 256);
    }

    #[test]
    fn zero_limits_that_would_refuse_everything_are_rejected() {
        let d = tempdir().unwrap();
        for item in [
            "max_conns",
            "max_conns_per_ip",
            "max_streams",
            "max_relayed_per_device",
            "unenrolled_idle_secs",
            "enroll_per_ip_per_min",
            "max_line",
            "request_timeout_secs",
            "connect_per_target_per_min",
            "register_per_min",
        ] {
            let var = format!("RAPP_RELAY_LIMIT_{}", item.to_uppercase());
            let err = load(d.path(), &env_of(&[(var.as_str(), "0")])).unwrap_err();
            assert!(err.to_string().contains(&format!("limits.{item}")), "{item}: {err}");
        }
        // 0 is meaningful ("off") for these.
        let env = env_of(&[
            ("RAPP_RELAY_LIMIT_LOCK_AFTER", "0"),
            ("RAPP_RELAY_LIMIT_LOCK_MAX_SECS", "0"),
            ("RAPP_RELAY_LIMIT_RELAY_BPS_TOTAL", "0"),
            ("RAPP_RELAY_LIMIT_RELAY_BPS_PER_STREAM", "0"),
        ]);
        assert!(load(d.path(), &env).is_ok());
    }

    #[test]
    fn env_sets_limits_and_flags() {
        let d = tempdir().unwrap();
        let e = env_of(&[
            ("RAPP_RELAY_LIMIT_MAX_CONNS", "5"),
            ("RAPP_RELAY_LIMIT_RELAY_BPS_TOTAL", "1000"),
            ("RAPP_RELAY_AUDIT_REQUIRED", "true"),
            ("RAPP_RELAY_ENROLL", "closed"),
            ("RAPP_RELAY_LOG", "debug"),
            ("RAPP_RELAY_METRICS", "127.0.0.1:9116"),
        ]);
        let c = load(d.path(), &e).unwrap();
        assert_eq!((c.limits.max_conns, c.limits.relay_bps_total), (5, 1000));
        assert!(c.audit.required);
        assert_eq!((c.enroll, c.log), (Enroll::Closed, LogLevel::Debug));
        assert_eq!(c.metrics, Some("127.0.0.1:9116".parse().unwrap()));
        let err = load(d.path(), &env_of(&[("RAPP_RELAY_LIMIT_MAX_CONNS", "x")])).unwrap_err();
        assert!(err.to_string().contains("RAPP_RELAY_LIMIT_MAX_CONNS"));
    }

    #[test]
    fn file_sets_enums_and_limits() {
        let d = tempdir().unwrap();
        std::fs::write(
            d.path().join("config.json"),
            r#"{"enroll":"closed","log":"debug","metrics":"127.0.0.1:1","limits":{"max_line":100}}"#,
        )
        .unwrap();
        let c = load(d.path(), &|_| None).unwrap();
        assert_eq!((c.enroll, c.log, c.limits.max_line), (Enroll::Closed, LogLevel::Debug, 100));
        assert!(c.metrics.is_some());
    }

    #[test]
    fn unknown_key_in_file_refuses_to_start_and_names_it() {
        let d = tempdir().unwrap();
        for (body, key) in [
            (r#"{"lisen":"x"}"#, "lisen"),
            (r#"{"limits":{"max_conn":1}}"#, "max_conn"),
            (r#"{"audit":{"keep":1}}"#, "keep"),
        ] {
            std::fs::write(d.path().join("config.json"), body).unwrap();
            let err = format!("{:#}", load(d.path(), &|_| None).unwrap_err());
            assert!(err.contains(key), "{err}");
        }
    }

    #[test]
    fn malformed_file_is_an_error() {
        let d = tempdir().unwrap();
        std::fs::write(d.path().join("config.json"), "{").unwrap();
        assert!(load(d.path(), &|_| None).is_err());
    }

    #[test]
    fn bad_value_names_the_item() {
        let d = tempdir().unwrap();
        let err = load(d.path(), &env_of(&[("RAPP_RELAY_ENROLL", "maybe")])).unwrap_err();
        assert!(err.to_string().contains("RAPP_RELAY_ENROLL"), "{err}");
        for (body, item) in [
            (r#"{"enroll":"maybe"}"#, "enroll"),
            (r#"{"listen":"x"}"#, "listen"),
            (r#"{"limits":{"max_conns":"x"}}"#, "limits.max_conns"),
            (r#"{"audit":{"required":"yes"}}"#, "audit.required"),
            (r#"{"limits":5}"#, "limits"),
        ] {
            std::fs::write(d.path().join("config.json"), body).unwrap();
            let err = format!("{:#}", load(d.path(), &|_| None).unwrap_err());
            assert!(err.contains(item), "{body}: {err}");
        }
    }

    #[test]
    fn metrics_must_be_loopback() {
        let d = tempdir().unwrap();
        let err = load(d.path(), &env_of(&[("RAPP_RELAY_METRICS", "0.0.0.0:9116")])).unwrap_err();
        assert!(err.to_string().contains("RAPP_RELAY_METRICS"));
        std::fs::write(d.path().join("config.json"), r#"{"metrics":"0.0.0.0:9116"}"#).unwrap();
        assert!(load(d.path(), &|_| None).is_err());
    }

    #[test]
    fn effective_config_serializes_without_secrets() {
        let v = serde_json::to_value(Config::default()).unwrap();
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(|s| s.as_str()).collect();
        keys.sort();
        assert_eq!(keys, ["activate", "admin", "audit", "enroll", "limits", "listen", "log", "metrics", "tcp", "tcp_relay"]);
    }

    #[test]
    fn tcp_activate_and_admin_from_file_and_env() {
        let d = tempdir().unwrap();
        std::fs::write(
            d.path().join("config.json"),
            r#"{"tcp":"off","tcp_relay":false,"activate":{"ttl_hours":2,"allow":["173.245.48.0/20","2400:cb00::/32"]}}"#,
        )
        .unwrap();
        let c = load(d.path(), &|_| None).unwrap();
        assert_eq!((c.tcp, c.tcp_relay, c.activate.ttl_hours), (None, false, 2));
        assert!(c.activate.allow[0].contains("173.245.50.1".parse().unwrap()));
        assert!(!c.activate.allow[0].contains("173.245.64.1".parse().unwrap()));
        assert!(c.activate.allow[1].contains("2400:cb00::1".parse().unwrap()));
        assert!(c.activate.allow[0].contains("::ffff:173.245.48.9".parse().unwrap()));
        let admin = "ab".repeat(32);
        let env = [
            ("RAPP_RELAY_TCP", "127.0.0.1:9"),
            ("RAPP_RELAY_TCP_RELAY", "on"),
            ("RAPP_RELAY_ACTIVATE_ALLOW", "10.0.0.1, 10.1.0.0/16"),
            ("RAPP_RELAY_ADMIN", admin.as_str()),
        ];
        let c = load(d.path(), &env_of(&env)).unwrap();
        assert_eq!(c.tcp, Some("127.0.0.1:9".parse().unwrap()));
        assert!(c.tcp_relay);
        assert_eq!(c.activate.allow.iter().map(|a| a.to_string()).collect::<Vec<_>>(), ["10.0.0.1/32", "10.1.0.0/16"]);
        assert_eq!(c.admin.as_deref(), Some(admin.as_str()));
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!((v["tcp"].as_str(), v["activate"]["allow"][1].as_str()), (Some("127.0.0.1:9"), Some("10.1.0.0/16")));
        let off = load(d.path(), &env_of(&[("RAPP_RELAY_TCP", "off")])).unwrap();
        assert_eq!(serde_json::to_value(&off).unwrap()["tcp"], "off");
    }

    #[test]
    fn a_bad_admin_id_or_range_refuses_to_start() {
        let d = tempdir().unwrap();
        for bad in ["abc", &"AB".repeat(32), &"g".repeat(64), &"a".repeat(65), "../x"] {
            let err = load(d.path(), &env_of(&[("RAPP_RELAY_ADMIN", bad)])).unwrap_err();
            assert!(err.to_string().contains("RAPP_RELAY_ADMIN"), "{bad}: {err}");
        }
        assert!(load(d.path(), &env_of(&[("RAPP_RELAY_ACTIVATE_ALLOW", "1.2.3.4/33")])).is_err());
        assert!(load(d.path(), &env_of(&[("RAPP_RELAY_ACTIVATE_TTL_HOURS", "0")])).is_err());
        assert!(load(d.path(), &env_of(&[("RAPP_RELAY_TCP", "nope")])).is_err());
        std::fs::write(d.path().join("config.json"), r#"{"activate":{"ttl_hours":24,"nope":1}}"#).unwrap();
        assert!(load(d.path(), &|_| None).is_err());
    }
}
