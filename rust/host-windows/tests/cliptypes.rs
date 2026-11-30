use rapp_host_windows::cliptypes::{
    dib_to_bgra, format_for_uti, html_unwrap, html_wrap, uti_for_format, Format,
};

#[test]
fn uti_format_round_trip_table() {
    assert_eq!(format_for_uti("public.utf8-plain-text"), Some(Format::UnicodeText));
    assert_eq!(format_for_uti("public.png"), Some(Format::Png));
    assert_eq!(format_for_uti("public.tiff"), Some(Format::Png));
    assert_eq!(format_for_uti("public.file-url"), Some(Format::FileList));
    assert_eq!(format_for_uti("public.html"), Some(Format::Html));
    assert_eq!(format_for_uti("public.rtf"), Some(Format::Rtf));
    assert_eq!(format_for_uti("com.unknown.type"), None);

    assert_eq!(uti_for_format(Format::UnicodeText), "public.utf8-plain-text");
    assert_eq!(uti_for_format(Format::Png), "public.png");
    assert_eq!(uti_for_format(Format::Dib), "public.png");
    assert_eq!(uti_for_format(Format::FileList), "public.file-url");
    assert_eq!(uti_for_format(Format::Html), "public.html");
    assert_eq!(uti_for_format(Format::Rtf), "public.rtf");
}

#[test]
fn html_wrap_and_unwrap_ascii_cjk_emoji() {
    for frag in ["<b>Hello</b>", "<p>你好，世界</p>", "<span>🚀🎉 emoji</span>"] {
        let wrapped = html_wrap(frag);
        let text = std::str::from_utf8(&wrapped).expect("utf-8");
        assert!(text.starts_with("Version:0.9\r\nStartHTML:"));
        assert_eq!(html_unwrap(&wrapped).as_deref(), Some(frag));
    }
}

fn make_header(width: i32, height: i32, bpp: u16, compression: u32) -> Vec<u8> {
    let mut h = vec![0u8; 40];
    h[0..4].copy_from_slice(&40u32.to_le_bytes());
    h[4..8].copy_from_slice(&width.to_le_bytes());
    h[8..12].copy_from_slice(&height.to_le_bytes());
    h[12..14].copy_from_slice(&1u16.to_le_bytes()); // planes
    h[14..16].copy_from_slice(&bpp.to_le_bytes());
    h[16..20].copy_from_slice(&compression.to_le_bytes());
    h
}

#[test]
fn dib_2x2_bottom_up_24bit() {
    let mut dib = make_header(2, 2, 24, 0);
    // Stride for 2px * 24bpp = 6 bytes -> padded to 8 bytes.
    // Bottom row (y=1): [10,20,30], [40,50,60], pad 2 bytes
    dib.extend_from_slice(&[10, 20, 30, 40, 50, 60, 0, 0]);
    // Top row (y=0): [1,2,3], [4,5,6], pad 2 bytes
    dib.extend_from_slice(&[1, 2, 3, 4, 5, 6, 0, 0]);

    let (w, h, bgra) = dib_to_bgra(&dib).expect("24-bit bottom-up");
    assert_eq!((w, h), (2, 2));
    assert_eq!(
        bgra,
        vec![
            1, 2, 3, 255, 4, 5, 6, 255,
            10, 20, 30, 255, 40, 50, 60, 255,
        ]
    );
}

#[test]
fn dib_2x2_top_down_32bit_and_truncated() {
    let mut dib = make_header(2, -2, 32, 0);
    dib.extend_from_slice(&[
        1, 2, 3, 255, 4, 5, 6, 128,
        7, 8, 9, 64, 10, 11, 12, 255,
    ]);
    let (w, h, bgra) = dib_to_bgra(&dib).expect("32-bit top-down");
    assert_eq!((w, h), (2, 2));
    assert_eq!(
        bgra,
        vec![
            1, 2, 3, 255, 4, 5, 6, 128,
            7, 8, 9, 64, 10, 11, 12, 255,
        ]
    );

    // Truncated DIB must return None.
    assert!(dib_to_bgra(&dib[..dib.len() - 1]).is_none());
    assert!(dib_to_bgra(&[0u8; 10]).is_none());
}
