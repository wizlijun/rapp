use rapp_host_windows::scale::downscale;

#[test]
fn checkerboard_4x4_to_2x2_is_uniform_grey() {
    let mut src = Vec::with_capacity(4 * 4 * 4);
    for y in 0..4 {
        for x in 0..4 {
            let v = if (x + y) % 2 == 0 { 0u8 } else { 255u8 };
            src.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let out = downscale(&src, 4, 4, 16, 2, 2).expect("4x4->2x2");
    assert_eq!(out.len(), 2 * 2 * 4);
    // Exact average of (0, 255, 255, 0) = 510 / 4 = 127.5 -> rounded half-up = 128
    for px in out.as_chunks::<4>().0 {
        assert_eq!(*px, [128, 128, 128, 255]);
    }
}

#[test]
fn non_integer_3x3_to_2x2_matches_hand_computed_area_average() {
    // 3x3 single-channel ramp (B=G=R=v, A=255):
    // [  0,  90, 180 ]
    // [ 90, 180, 270->255 ]
    // [180, 255, 255 ]
    let vals = [0u8, 90, 180, 90, 180, 255, 180, 255, 255];
    let mut src = Vec::with_capacity(9 * 4);
    for &v in &vals {
        src.extend_from_slice(&[v, v, v, 255]);
    }
    let out = downscale(&src, 3, 3, 12, 2, 2).expect("3x3->2x2");
    // Top-left dst pixel covers [0, 1.5] x [0, 1.5], area = 2.25 (weights 4, 2, 2, 1 out of 9):
    // (4*0 + 2*90 + 2*90 + 1*180) / 9 = 540 / 9 = 60.
    assert_eq!(&out[0..4], &[60, 60, 60, 255]);
    // Bottom-right covers [1.5, 3] x [1.5, 3], weights 1, 2, 2, 4 out of 9:
    // (1*180 + 2*255 + 2*255 + 4*255) / 9 = (180 + 2040) / 9 = 2220 / 9 = 246.666 -> 247.
    assert_eq!(&out[12..16], &[247, 247, 247, 255]);
}

#[test]
fn equal_sizes_and_1x1_and_upscale_rejected() {
    let src = vec![10, 20, 30, 255, 40, 50, 60, 255];
    assert_eq!(downscale(&src, 2, 1, 8, 2, 1), Some(src.clone()));
    assert_eq!(downscale(&src[..4], 1, 1, 4, 1, 1), Some(src[..4].to_vec()));
    assert_eq!(downscale(&src, 2, 1, 8, 3, 1), None);
    assert_eq!(downscale(&src, 2, 1, 8, 2, 2), None);
    assert_eq!(downscale(&src, 2, 1, 8, 0, 1), None);
}
