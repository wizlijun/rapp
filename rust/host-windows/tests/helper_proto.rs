//! Portable tests for `helper::proto` (Plan F Task 4 Step 1).

use rapp_host_windows::helper::proto::{
    decode_from_helper, decode_head, decode_to_helper, encode, FromHelper, ToHelper, WindowOp,
    HELPER_V, KIND_FROM_HELPER, KIND_TO_HELPER, MAX_PAYLOAD,
};

#[test]
fn proto_round_trip() {
    let to_cases = vec![
        ToHelper::Hello { v: HELPER_V },
        ToHelper::Capture { display: 7, on: true },
        ToHelper::Capture { display: 7, on: false },
        ToHelper::Ack { display: 7, seq: 42 },
        ToHelper::Mouse { kind: 1, x: 100.5, y: 200.25, button: 0, flags: 3, clicks: 2 },
        ToHelper::Scroll { x: 10.0, y: 20.0, dx: -1.5, dy: 3.0, flags: 0 },
        ToHelper::Key { code: 0x24, down: true, flags: 0x10000 },
        ToHelper::Text { units: vec![0x0041, 0x4E2D, 0xD83D, 0xDE00] },
        ToHelper::Release { keys: vec![0x38, 0x3B], buttons: vec![0, 1] },
        ToHelper::Wake,
        ToHelper::Window { hwnd: 0x1234_5678, op: WindowOp::Raise },
        ToHelper::Window { hwnd: 0x1234_5678, op: WindowOp::Move { x: -10, y: 50 } },
        ToHelper::Window { hwnd: 0x1234_5678, op: WindowOp::Resize { w: 800, h: 600 } },
        ToHelper::Window { hwnd: 0x1234_5678, op: WindowOp::Close },
    ];
    for msg in to_cases {
        let frame = encode(KIND_TO_HELPER, &msg);
        let (kind, len) = decode_head(&frame).expect("valid header");
        assert_eq!(kind, KIND_TO_HELPER);
        assert_eq!(len, frame.len() - 5);
        let back = decode_to_helper(kind, &frame[5..]).expect("valid ToHelper");
        assert_eq!(back, msg);
    }

    let from_cases = vec![
        FromHelper::Ready { v: HELPER_V, desktop: "Default".into() },
        FromHelper::Desktop { name: "Winlogon".into() },
        FromHelper::Surface {
            display: 1,
            handle: 0xDEAD_BEEF,
            bytes: 1920 * 1080 * 4,
            width: 1920,
            height: 1080,
            stride: 1920 * 4,
        },
        FromHelper::Frame { display: 1, seq: 9, dirty: vec![[0, 0, 100, 50], [200, 10, 32, 32]] },
        FromHelper::Gone { display: 1 },
        FromHelper::Error { text: "no output".into() },
    ];
    for msg in from_cases {
        let frame = encode(KIND_FROM_HELPER, &msg);
        let (kind, len) = decode_head(&frame).expect("valid header");
        assert_eq!(kind, KIND_FROM_HELPER);
        assert_eq!(len, frame.len() - 5);
        let back = decode_from_helper(kind, &frame[5..]).expect("valid FromHelper");
        assert_eq!(back, msg);
    }
}

#[test]
fn oversized_payload_is_refused() {
    let over = (MAX_PAYLOAD + 1) as u32;
    let mut head = [0u8; 5];
    head[0] = KIND_TO_HELPER;
    head[1..5].copy_from_slice(&over.to_le_bytes());
    assert!(decode_head(&head).is_none());

    let exact = MAX_PAYLOAD as u32;
    head[1..5].copy_from_slice(&exact.to_le_bytes());
    assert_eq!(decode_head(&head), Some((KIND_TO_HELPER, MAX_PAYLOAD)));

    let big = vec![b' '; MAX_PAYLOAD + 1];
    assert!(decode_to_helper(KIND_TO_HELPER, &big).is_err());
    assert!(decode_from_helper(KIND_FROM_HELPER, &big).is_err());
}

#[test]
fn unknown_kind_closes() {
    for bad_kind in [0u8, 3u8, 42u8, 255u8] {
        let head = [bad_kind, 2, 0, 0, 0];
        assert!(decode_head(&head).is_none(), "kind {bad_kind} must be refused");
    }
    assert!(decode_to_helper(KIND_FROM_HELPER, b"{}").is_err());
    assert!(decode_from_helper(KIND_TO_HELPER, b"{}").is_err());
}

#[test]
fn text_debug_output_has_no_content() {
    let secret: Vec<u16> = "S3cr3".encode_utf16().collect();
    let msg = ToHelper::Text { units: secret };
    let dbg = format!("{msg:?}");
    assert_eq!(dbg, "Text { units: <5> }");
    assert!(!dbg.contains("S3cr3"));
    assert!(!dbg.contains("83")); // 'S' == 83
}
