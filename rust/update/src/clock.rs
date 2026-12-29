//! A wrong clock on this computer, told apart from a changed signature (sf-clock, 东家 12-26; reliability step 1 §5.2).
//!
//! Two signs, either is enough: codesign (or the Security framework under it) says the signing time is later than this
//! computer's clock ([`clock_said`]), or this computer's clock is more than [`SKEW_MAX_SECS`] away from the `Date` of a
//! response the update fetched anyway ([`header_date`]; no request is made for it). No `Date`: no judgement.

use crate::said;
use serde_json::json;

/// More than this between this computer's clock and a server's `Date`: the clock is wrong.
pub const SKEW_MAX_SECS: i64 = 600;

/// The code of the words that say the clock is wrong (i18n spec §2.3).
pub const CLOCK_CODE: &str = "upd_clock_wrong";

/// What codesign and the Security framework print when the clock is behind the signature, lower case. From
/// `/usr/bin/codesign` (macOS 27): "%s: postdated timestamp or bad system clock", "%s: postdated signing date or bad
/// system clock", "%s: WARNING: local time diverges from timestamp by %g seconds - check your system clock", "%s:
/// timestamps differ by %g seconds - check your system clock"; from Security.framework's headers:
/// `CSSMERR_TP_CERT_NOT_VALID_YET` ("A cert in the chain was not yet valid"), `errSecCertificateNotValidYet` (-67819,
/// "The certificate is not yet valid."), `errSecCRLNotValidYet` ("The CRL is not yet valid.").
const CLOCK_WORDS: [&str; 6] =
    ["postdated", "bad system clock", "check your system clock", "not_valid_yet", "not yet valid", "notvalidyet"];

/// `out` (codesign's stdout and stderr) says the clock is behind the signature or its certificate.
pub fn clock_said(out: &str) -> bool {
    let out = out.to_ascii_lowercase();
    CLOCK_WORDS.iter().any(|w| out.contains(w)) || out.contains("-67819")
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// An HTTP date (IMF-fixdate, RFC 9110 §5.6.7: `Sun, 06 Nov 1994 08:49:37 GMT`) as epoch seconds.
pub fn http_date(s: &str) -> Option<u64> {
    let mut w = s.split_whitespace();
    let _day = w.next()?.strip_suffix(',')?;
    let d: i64 = w.next()?.parse().ok()?;
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let mon = w.next()?.to_ascii_lowercase();
    let m = MONTHS.iter().position(|x| *x == mon)? as i64 + 1;
    let y: i64 = w.next()?.parse().ok()?;
    let mut t = w.next()?.split(':').map(|p| p.parse::<i64>().ok());
    let (hh, mm, ss) = (t.next()??, t.next()??, t.next()??);
    if w.next()? != "GMT" || w.next().is_some() || t.next().is_some() {
        return None;
    }
    if !(1..=31).contains(&d) || !(1970..=9999).contains(&y) || hh > 23 || mm > 59 || ss > 60 || hh < 0 || mm < 0 || ss < 0 {
        return None;
    }
    u64::try_from(days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss).ok()
}

/// Epoch seconds as an HTTP date (IMF-fixdate), as a server sends it; for fakes of curl's `-D` output.
pub fn format_http_date(secs: u64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // civil_from_days (H. Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let wd = DAYS[days.rem_euclid(7) as usize];
    let (hh, mm, ss) = (rest / 3600, rest / 60 % 60, rest % 60);
    format!("{wd}, {d:02} {} {y} {hh:02}:{mm:02}:{ss:02} GMT", MONTHS[(m - 1) as usize])
}

/// The `Date` of the last response in curl's `-D` output (after redirects there is one block of headers each).
pub fn header_date(headers: &str) -> Option<u64> {
    headers.lines().rev().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case("date").then(|| http_date(v.trim())).flatten()
    })
}

/// How far this computer's clock (`local`) is ahead of a server's (`server`), in seconds; behind is negative.
pub fn skew(local: u64, server: u64) -> i64 {
    local as i64 - server as i64
}

/// The clock is wrong by `skew`: more than [`SKEW_MAX_SECS`] either way. None (no `Date` was got): no judgement.
pub fn skew_wrong(skew: Option<i64>) -> bool {
    skew.is_some_and(|s| s.abs() > SKEW_MAX_SECS)
}

/// `skew` for a person: `(n, "h")` in whole hours from an hour up, else `(n, "min")` in whole minutes.
pub fn amount(skew: i64) -> (u64, &'static str) {
    let s = skew.unsigned_abs();
    if s >= 3600 {
        ((s + 1800) / 3600, "h")
    } else {
        ((s + 30) / 60, "min")
    }
}

/// Where the clock is set to set itself, in the words of this computer's settings: `(os, place)`.
fn settings() -> (&'static str, &'static str) {
    let os = if cfg!(windows) {
        "win"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "mac"
    };
    (os, place(os))
}

/// The place of `os` (`mac`, `win` or `linux`): its settings, or on Linux the command (Linux alignment check #5).
fn place(os: &str) -> &'static str {
    match os {
        "win" => "设置 › 时间和语言 › 日期和时间",
        "linux" => "在这台上运行 sudo timedatectl set-ntp true",
        _ => "系统设置 › 通用 › 日期与时间",
    }
}

/// Why the new version did not go in: the clock is `skew` seconds off (None: off, by how much is not known), said with
/// [`CLOCK_CODE`] and its blanks `dir` (`slow`, `fast` or `wrong`), `n` and `unit` (`h` or `min`) when known, and `os`
/// (`mac`, `win` or `linux`).
pub fn clock_reason(skew: Option<i64>) -> String {
    let (os, where_) = settings();
    let fix = format!("把系统时间改成自动设置（{where_}），改好后 rApp 会自己装。");
    match skew.filter(|s| s.abs() > SKEW_MAX_SECS) {
        Some(s) => {
            let (n, unit) = amount(s);
            let zh_unit = if unit == "h" { "小时" } else { "分钟" };
            let (dir, said_dir, what) =
                if s < 0 { ("slow", "慢", "新版本的签名看起来在未来") } else { ("fast", "快", "新版本的签名时间对不上") };
            said::say(
                CLOCK_CODE,
                json!({"dir": dir, "n": n.to_string(), "unit": unit, "os": os}),
                format!("这台电脑的时间{said_dir}了约 {n} {zh_unit}，{what}，所以没装。{fix}"),
            )
        }
        None => said::say(
            CLOCK_CODE,
            json!({"dir": "wrong", "os": os}),
            format!("这台电脑的时间不对，新版本的签名看起来在未来，所以没装。{fix}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What codesign prints with this computer's clock behind the signature (from /usr/bin/codesign's own words and
    /// Security.framework's), and what it prints otherwise.
    #[test]
    fn codesign_words_for_a_wrong_clock() {
        for out in [
            "/Applications/rapp.app: postdated timestamp or bad system clock",
            "/Users/a/Library/Caches/rapp/update/0.15.276/rapp.app: postdated signing date or bad system clock",
            "rapp.app: WARNING: local time diverges from timestamp by 27000 seconds - check your system clock",
            "rapp.app: timestamps differ by 26990 seconds - check your system clock",
            "rapp.app: CSSMERR_TP_CERT_NOT_VALID_YET",
            "rapp.app: The certificate is not yet valid.",
            "rapp.app: The CRL is not yet valid.",
            "rapp.app: errSecCertificateNotValidYet",
            "rapp.app: Error Domain=NSOSStatusErrorDomain Code=-67819",
        ] {
            assert!(clock_said(out), "{out}");
        }
        for out in [
            "",
            "rapp.app: valid on disk\nrapp.app: satisfies its Designated Requirement",
            "rapp.app: a sealed resource is missing or invalid",
            "rapp.app: code object is not signed at all",
            "rapp.app: CSSMERR_TP_CERT_EXPIRED",
            "designated => identifier \"com.rapphub.rapp\" and anchor apple generic",
            "Timestamp=Dec 26, 2026 at 09:12:03",
        ] {
            assert!(!clock_said(out), "{out}");
        }
    }

    #[test]
    fn http_dates() {
        assert_eq!(http_date("Sun, 06 Nov 1994 08:49:37 GMT"), Some(784_111_777));
        assert_eq!(http_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(http_date("Sat, 26 Dec 2026 06:00:00 GMT"), Some(1_798_264_800));
        assert_eq!(http_date("Tue, 29 Feb 2028 12:00:00 GMT"), Some(1_835_438_400));
        for bad in ["", "Sun, 06 Nov 1994 08:49:37", "Sun, 06 Nov 1994 08:49:37 PST", "Sunday, 06-Nov-94 08:49:37 GMT",
            "Sun, 06 Foo 1994 08:49:37 GMT", "Sun, 32 Nov 1994 08:49:37 GMT", "Sun, 06 Nov 1994 25:49:37 GMT", "1735000000"]
        {
            assert_eq!(http_date(bad), None, "{bad}");
        }
    }

    #[test]
    fn http_dates_round_trip() {
        assert_eq!(format_http_date(784_111_777), "Sun, 06 Nov 1994 08:49:37 GMT");
        assert_eq!(format_http_date(0), "Thu, 01 Jan 1970 00:00:00 GMT");
        for t in [1_798_264_800, 1_835_438_400, 4_102_444_799, 951_782_400] {
            assert_eq!(http_date(&format_http_date(t)), Some(t), "{}", format_http_date(t));
        }
    }

    /// After a redirect curl -D holds two blocks; the last response's Date counts, in any case of the name.
    #[test]
    fn the_last_date_of_the_headers() {
        let h = "HTTP/2 302\r\ndate: Sat, 26 Dec 2026 06:00:00 GMT\r\nlocation: https://x\r\n\r\n\
                 HTTP/2 200\r\nContent-Type: application/json\r\nDATE: Sat, 26 Dec 2026 06:00:02 GMT\r\n\r\n";
        assert_eq!(header_date(h), Some(1_798_264_802));
        assert_eq!(header_date("HTTP/2 200\r\ncontent-length: 3\r\n\r\n"), None);
        assert_eq!(header_date(""), None);
        assert_eq!(header_date("HTTP/1.1 200 OK\r\nDate: garbage\r\n"), None);
    }

    /// 7 hours behind is wrong, 5 minutes is not, no Date says nothing (东家 12-26: 10 minutes either way).
    #[test]
    fn ten_minutes_either_way() {
        let server = 1_798_264_800;
        assert_eq!(skew(server - 7 * 3600, server), -7 * 3600);
        assert!(skew_wrong(Some(skew(server - 7 * 3600, server))));
        assert!(skew_wrong(Some(7 * 3600)));
        assert!(!skew_wrong(Some(skew(server - 5 * 60, server))));
        assert!(!skew_wrong(Some(5 * 60)));
        assert!(!skew_wrong(Some(SKEW_MAX_SECS)) && skew_wrong(Some(SKEW_MAX_SECS + 1)));
        assert!(!skew_wrong(None));
    }

    #[test]
    fn how_much_in_hours_or_minutes() {
        assert_eq!(amount(-7 * 3600 - 20 * 60), (7, "h"));
        assert_eq!(amount(-7 * 3600 - 40 * 60), (8, "h"));
        assert_eq!(amount(3600), (1, "h"));
        assert_eq!(amount(-(40 * 60 + 10)), (40, "min"));
        assert_eq!(amount(11 * 60), (11, "min"));
    }

    /// Linux alignment check #5: a Raspberry Pi has no clock of its own; the fix is the command that turns its time
    /// setting on, not a Mac's settings.
    #[test]
    fn each_system_says_its_own_place() {
        assert_eq!(place("linux"), "在这台上运行 sudo timedatectl set-ntp true");
        assert_eq!(place("mac"), "系统设置 › 通用 › 日期与时间");
        assert_eq!(place("win"), "设置 › 时间和语言 › 日期和时间");
        let here = if cfg!(windows) { "win" } else if cfg!(target_os = "linux") { "linux" } else { "mac" };
        assert_eq!(settings(), (here, place(here)));
    }

    #[test]
    fn the_reason_says_how_far_and_what_to_do() {
        let (os, where_) = settings();
        let slow = clock_reason(Some(-7 * 3600 - 300));
        assert_eq!(slow, format!("这台电脑的时间慢了约 7 小时，新版本的签名看起来在未来，所以没装。把系统时间改成自动设置（{where_}），改好后 rApp 会自己装。"));
        let p = &said::parts_of(&slow).unwrap()[0];
        assert_eq!(p.code, CLOCK_CODE);
        assert_eq!(serde_json::Value::Object(p.args.clone()), json!({"dir": "slow", "n": "7", "unit": "h", "os": os}));
        let fast = clock_reason(Some(25 * 60));
        assert!(fast.starts_with("这台电脑的时间快了约 25 分钟，新版本的签名时间对不上，所以没装。"), "{fast}");
        assert_eq!(said::parts_of(&fast).unwrap()[0].args["unit"], "min");
        let unknown = clock_reason(None);
        assert!(unknown.starts_with("这台电脑的时间不对，"), "{unknown}");
        assert_eq!(serde_json::Value::Object(said::parts_of(&unknown).unwrap()[0].args.clone()), json!({"dir": "wrong", "os": os}));
        // Within ten minutes the amount is not said: codesign alone said the clock is wrong.
        assert_eq!(clock_reason(Some(-120)), unknown);
    }
}
