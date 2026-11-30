use rapp_host_windows::scrollmap::{ScrollAcc, PIXELS_PER_NOTCH, WHEEL_DELTA};

#[test]
fn notch_accumulation_and_signs() {
    let mut acc = ScrollAcc::new();
    assert_eq!(acc.push(0.0, PIXELS_PER_NOTCH), (0, WHEEL_DELTA));
    assert_eq!(acc.push(0.0, 24.0), (0, 0));
    assert_eq!(acc.push(0.0, 24.0), (0, WHEEL_DELTA));
    assert_eq!(acc.push(-PIXELS_PER_NOTCH, -PIXELS_PER_NOTCH), (-WHEEL_DELTA, -WHEEL_DELTA));
}

#[test]
fn extreme_values_do_not_overflow() {
    let mut acc = ScrollAcc::new();
    let (hx, vy) = acc.push(10_000.0, -10_000.0);
    assert!(hx > 0);
    assert!(vy < 0);
    assert_eq!(hx, -vy);
    assert_eq!(acc.push(f32::NAN, f32::INFINITY), (0, 0));
}
