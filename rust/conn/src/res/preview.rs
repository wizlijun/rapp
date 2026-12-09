//! A smaller copy of a picture or video that a session of another device handed over (spec §18), got before the file
//! itself: that device makes it, and is asked again until it is there.

use super::fetch::{fetch, Giver, Want};
use super::{store, BROKEN};
use rapp_net::line::err;
use serde_json::Value;
use std::path::Path;
use std::time::Duration;
use tokio::time::Instant;

/// What a preview is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Image,
    Video,
}

impl Kind {
    /// The end of the name of its preview.
    pub fn ext(self) -> &'static str {
        match self {
            Kind::Image => "jpg",
            Kind::Video => "mp4",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Image => "image",
            Kind::Video => "video",
        }
    }
}

/// Which files have a preview, by the end of their name in any case. A gif moves, and its preview would not. The same lists
/// as `previewKindOf` in `gui/lib/view/show_copy.dart`.
pub fn kind_of(path: &str) -> Option<Kind> {
    let name = path.rsplit(['/', '\\']).next()?;
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    match ext.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "heic" => Some(Kind::Image),
        "mp4" | "mov" | "m4v" => Some(Kind::Video),
        _ => None,
    }
}

/// The error of a file that has none: the original is got instead.
pub const NO_PREVIEW: &str = "no preview";

/// How often a device that is making the preview is asked again.
pub const POLL_EVERY: Duration = Duration::from_secs(1);
/// How long it may take from the first ask.
pub const MAKING_MOST: Duration = Duration::from_secs(15 * 60);

/// The preview of `want.path` of `device` in its place (`store::preview_path`), as `fetch` has it, with `orig` and `w`/`h`
/// from the other device; a stale one has `bytes` too. `{"ok":true,"original":true}`: the original is to be got instead.
/// While the other device makes it, `making` is told how far it is and how many files are before it, and the device is
/// asked again until `MAKING_MOST` is over (`NO_PREVIEW`) or the preview is no longer wanted (`BROKEN`).
pub async fn fetch_preview(data: &Path, device: &str, giver: &impl Giver, want: &Want<'_>, mut making: impl FnMut(u8, u32), moved: &mut u64) -> Value {
    let Some(kind) = kind_of(want.path) else { return err(NO_PREVIEW) };
    let dest = match store::preview_path(data, device, want.path, kind) {
        Ok(dest) => dest,
        Err(why) => return err(why),
    };
    let want = Want { preview: true, ..*want };
    let began = Instant::now();
    loop {
        let r = fetch(data, &dest, giver, &want, moved).await;
        if r["making"] != true {
            return r;
        }
        making(r["pct"].as_u64().unwrap_or(0) as u8, r["ahead"].as_u64().unwrap_or(0) as u32);
        if began.elapsed() >= MAKING_MOST {
            return err(NO_PREVIEW);
        }
        tokio::select! {
            biased;
            _ = giver.unwanted() => return err(BROKEN),
            _ = tokio::time::sleep(POLL_EVERY) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_of_table() {
        assert_eq!(kind_of("/a/B.PNG"), Some(Kind::Image));
        assert_eq!(kind_of("/a/c.heic"), Some(Kind::Image));
        assert_eq!(kind_of("/a/v.MOV"), Some(Kind::Video));
        for none in ["/a/x.gif", "/a/png", "/a/.mp4", "/a.png/x", "/a/x.txt", ""] {
            assert_eq!(kind_of(none), None, "{none}");
        }
        assert_eq!((Kind::Image.ext(), Kind::Video.ext(), Kind::Image.as_str(), Kind::Video.as_str()), ("jpg", "mp4", "image", "video"));
    }
}
