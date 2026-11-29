//! Text recognition via `Windows.Media.Ocr.OcrEngine` for `zh-Hans` and `en` (Task 9, Probe H7).
//!
//! If either language pack is missing, `try_new()` returns `None` so `Parts.text` is `None`.

use rapp_host_core::state::detectors::TextReader;
use rapp_host_core::state::rule_image::{RuleImage, RuleRect};
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, IBuffer};

/// OCR reader backed by Windows.Media.Ocr (zh-Hans primary, en fallback/companion).
pub struct WinOcrReader {
    zh: OcrEngine,
    en: OcrEngine,
}

// SAFETY: `OcrEngine` is an agile WinRT object (`MarshalingType.Agile`) and only accessed via `&mut self`.
unsafe impl Send for WinOcrReader {}

impl WinOcrReader {
    /// Creates an OCR reader only if BOTH `zh-Hans` and `en` OCR language packs are installed.
    pub fn try_new() -> Option<Self> {
        let zh_lang = Language::CreateLanguage(&HSTRING::from("zh-Hans")).ok()?;
        let en_lang = Language::CreateLanguage(&HSTRING::from("en-US")).ok()?;
        if !OcrEngine::IsLanguageSupported(&zh_lang).ok()? {
            return None;
        }
        if !OcrEngine::IsLanguageSupported(&en_lang).ok()? {
            return None;
        }
        let zh = OcrEngine::TryCreateFromLanguage(&zh_lang).ok()?;
        let en = OcrEngine::TryCreateFromLanguage(&en_lang).ok()?;
        Some(Self { zh, en })
    }

    fn crop_to_bitmap(image: &RuleImage, rect: RuleRect) -> Option<SoftwareBitmap> {
        if rect.w <= 0 || rect.h <= 0 || image.width == 0 || image.height == 0 {
            return None;
        }
        let x0 = rect.x.clamp(0, image.width as i64) as usize;
        let y0 = rect.y.clamp(0, image.height as i64) as usize;
        let x1 = rect.max_x().clamp(x0 as i64, image.width as i64) as usize;
        let y1 = rect.max_y().clamp(y0 as i64, image.height as i64) as usize;
        let w = x1.saturating_sub(x0);
        let h = y1.saturating_sub(y0);
        if w == 0 || h == 0 {
            return None;
        }

        let mut cropped = vec![0u8; w * h * 4];
        let src_stride = image.width * 4;
        for row in 0..h {
            let s = (y0 + row) * src_stride + x0 * 4;
            let d = row * w * 4;
            if s + w * 4 <= image.pixels.len() {
                cropped[d..d + w * 4].copy_from_slice(&image.pixels[s..s + w * 4]);
            }
        }

        let writer = DataWriter::new().ok()?;
        writer.WriteBytes(&cropped).ok()?;
        let buffer: IBuffer = writer.DetachBuffer().ok()?;
        SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            w as i32,
            h as i32,
        )
        .ok()
    }

    fn recognize_with(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> Vec<String> {
        let Ok(op) = engine.RecognizeAsync(bitmap) else {
            return Vec::new();
        };
        let Ok(result) = op.get() else {
            return Vec::new();
        };
        let Ok(lines) = result.Lines() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Ok(count) = lines.Size() {
            for i in 0..count {
                if let Ok(line) = lines.GetAt(i) {
                    if let Ok(text) = line.Text() {
                        let s = text.to_string().trim().to_string();
                        if !s.is_empty() {
                            out.push(s);
                        }
                    }
                }
            }
        }
        out
    }
}

impl TextReader for WinOcrReader {
    fn lines(&mut self, image: &RuleImage, rect: RuleRect) -> Vec<String> {
        let Some(bitmap) = Self::crop_to_bitmap(image, rect) else {
            return Vec::new();
        };
        // `zh-Hans` engine handles mixed Chinese + Latin + digits; fall back to `en` if it yields nothing.
        let mut lines = Self::recognize_with(&self.zh, &bitmap);
        if lines.is_empty() {
            lines = Self::recognize_with(&self.en, &bitmap);
        }
        let _ = bitmap.Close();
        lines
    }

    fn ready(&self) -> bool {
        true
    }
}
