use rapp_host_windows::ids::{display_id, window_id};

#[test]
fn window_id_takes_low_32_bits_and_never_zero_for_real_hwnd() {
    assert_eq!(window_id(0), 0);
    assert_eq!(window_id(0x0001_0204), 0x0001_0204);
    #[cfg(target_pointer_width = "64")]
    {
        assert_eq!(window_id(0x0000_0005_0012_3456), 0x0012_3456);
        assert_ne!(window_id(0x0000_0002_0000_0000), 0);
    }
}

#[test]
fn display_id_known_values() {
    // Reference FNV-1a 32-bit over lowercased strings:
    // "\\?\display#del4123#5&1234567&0&uid4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}"
    // "\\.\display1"
    // "\\.\display2"
    fn ref_fnv1a(s: &str) -> u32 {
        let mut h: u32 = 0x811c_9dc5;
        for b in s.to_lowercase().as_bytes() {
            h ^= u32::from(*b);
            h = h.wrapping_mul(0x0100_0193);
        }
        if h == 0 { 1 } else { h }
    }

    let p1 = r"\\?\DISPLAY#DEL4123#5&1234567&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
    let p2 = r"\\.\DISPLAY1";
    let p3 = r"\\.\DISPLAY2";

    assert_eq!(display_id(p1), ref_fnv1a(p1));
    assert_eq!(display_id(p2), ref_fnv1a(p2));
    assert_eq!(display_id(p3), ref_fnv1a(p3));

    // Exact golden FNV-1a 32-bit values for stability across releases.
    assert_eq!(display_id(p1), 0xe11f_5e09);
    assert_eq!(display_id(p2), 0xfa5c_e78a);
    assert_eq!(display_id(p3), 0xf95c_e5f7);

    // Case-insensitive.
    assert_eq!(display_id(r"\\.\DISPLAY1"), display_id(r"\\.\display1"));
    assert_ne!(display_id(p2), display_id(p3));
    assert_ne!(display_id(p1), 0);
}
