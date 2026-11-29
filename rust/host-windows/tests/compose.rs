use rapp_host_windows::compose::{compose, Layer};

fn solid(w: usize, h: usize, bgra: [u8; 4]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(w * h * 4);
    for _ in 0..(w * h) {
        buf.extend_from_slice(&bgra);
    }
    buf
}

fn px(buf: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
    let i = (y * w + x) * 4;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

#[test]
fn zero_layers_is_opaque_black() {
    let out = compose(3, 2, &[]);
    assert_eq!(out.len(), 3 * 2 * 4);
    for chunk in out.as_chunks::<4>().0 {
        assert_eq!(*chunk, [0, 0, 0, 255]);
    }
}

#[test]
fn two_overlapping_opaque_layers_front_wins() {
    let back = solid(4, 4, [10, 20, 30, 255]);
    let front = solid(2, 2, [200, 150, 100, 0]); // opaque flag forces alpha=255
    let out = compose(
        4,
        4,
        &[
            Layer { x: 0, y: 0, width: 4, height: 4, bgra: &back, stride: 16, opaque: true },
            Layer { x: 1, y: 1, width: 2, height: 2, bgra: &front, stride: 8, opaque: true },
        ],
    );
    assert_eq!(px(&out, 4, 0, 0), [10, 20, 30, 255]);
    assert_eq!(px(&out, 4, 1, 1), [200, 150, 100, 255]);
    assert_eq!(px(&out, 4, 2, 2), [200, 150, 100, 255]);
    assert_eq!(px(&out, 4, 3, 3), [10, 20, 30, 255]);
}

#[test]
fn layer_half_outside_canvas() {
    let red = solid(4, 4, [0, 0, 255, 255]);
    let out = compose(
        4,
        4,
        &[Layer { x: -2, y: 2, width: 4, height: 4, bgra: &red, stride: 16, opaque: true }],
    );
    assert_eq!(px(&out, 4, 0, 0), [0, 0, 0, 255]);
    assert_eq!(px(&out, 4, 0, 2), [0, 0, 255, 255]);
    assert_eq!(px(&out, 4, 1, 3), [0, 0, 255, 255]);
    assert_eq!(px(&out, 4, 2, 3), [0, 0, 0, 255]);
}

#[test]
fn premultiplied_half_alpha_over_white() {
    let white = solid(2, 2, [255, 255, 255, 255]);
    // 50% alpha premultiplied red: R = 128, G = 0, B = 0, A = 128
    let half_red = solid(2, 2, [0, 0, 128, 128]);
    let out = compose(
        2,
        2,
        &[
            Layer { x: 0, y: 0, width: 2, height: 2, bgra: &white, stride: 8, opaque: true },
            Layer { x: 0, y: 0, width: 2, height: 2, bgra: &half_red, stride: 8, opaque: false },
        ],
    );
    // dst = 255, inv = 255 - 128 = 127, (255*127 + 127)/255 = 127; R = 128 + 127 = 255
    assert_eq!(px(&out, 2, 0, 0), [127, 127, 255, 255]);
}

#[test]
fn layer_with_padded_stride() {
    let mut padded = vec![0xAAu8; 2 * 16]; // 2 rows, width=2 (8 bytes), stride=16
    padded[0..4].copy_from_slice(&[1, 2, 3, 255]);
    padded[4..8].copy_from_slice(&[4, 5, 6, 255]);
    padded[16..20].copy_from_slice(&[7, 8, 9, 255]);
    padded[20..24].copy_from_slice(&[10, 11, 12, 255]);
    let out = compose(
        2,
        2,
        &[Layer { x: 0, y: 0, width: 2, height: 2, bgra: &padded, stride: 16, opaque: true }],
    );
    assert_eq!(px(&out, 2, 0, 0), [1, 2, 3, 255]);
    assert_eq!(px(&out, 2, 1, 0), [4, 5, 6, 255]);
    assert_eq!(px(&out, 2, 0, 1), [7, 8, 9, 255]);
    assert_eq!(px(&out, 2, 1, 1), [10, 11, 12, 255]);
}
