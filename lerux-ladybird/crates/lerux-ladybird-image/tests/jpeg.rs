use lerux_ladybird_image::{decode_jpeg, JpegError};

const DOT: &[u8] =
    include_bytes!("../../../../support/payload/fixtures/browser/sample/jpeg/dot.jpg");

#[test]
fn baseline_gray_block_is_mid_gray() {
    let image = decode_jpeg(DOT).expect("jpeg");
    assert_eq!(image.width(), 8);
    assert_eq!(image.height(), 8);
    assert!(image
        .pixels()
        .chunks(4)
        .all(|pixel| pixel == [128, 128, 128, 255]));
}

#[test]
fn ac_coefficient_uses_the_scan_order_quant_slot() {
    let image = decode_jpeg(&ac_jpeg()).expect("jpeg");
    assert_eq!(image.width(), 8);
    assert_eq!(image.height(), 8);
    let samples: Vec<u8> = image
        .pixels()
        .chunks(4)
        .map(|pixel| {
            assert_eq!(pixel[0], pixel[1]);
            assert_eq!(pixel[1], pixel[2]);
            assert_eq!(pixel[3], 255);
            pixel[0]
        })
        .collect();
    // Scan slot 2 is natural frequency 8. The table stores 5 at slot 2 and 1
    // at slot 8, so the wrong index is a flat 128.
    let mut expected = [0u8; 64];
    for (row, sample) in [129, 129, 128, 128, 128, 128, 127, 127]
        .into_iter()
        .enumerate()
    {
        expected[row * 8..(row + 1) * 8].fill(sample);
    }
    assert_eq!(samples, expected);
}

#[test]
fn oversized_frame_is_rejected() {
    assert_eq!(
        decode_jpeg(&oversized_jpeg()).err(),
        Some(JpegError::Unsupported)
    );
}

#[test]
fn progressive_jpeg_is_rejected() {
    let mut bytes = DOT.to_vec();
    let sof = bytes
        .windows(2)
        .position(|marker| marker == [0xff, 0xc0])
        .expect("sof");
    bytes[sof + 1] = 0xc2;
    assert_eq!(decode_jpeg(&bytes).err(), Some(JpegError::Unsupported));
}

/// One gray block. The AC Huffman value `0x11` is a run of one and a size of
/// one, so the coefficient lands on scan slot 2. Slot 2 is 5 and natural
/// index 8 is 1.
fn ac_jpeg() -> Vec<u8> {
    let mut quant = [1u8; 64];
    quant[2] = 5;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&[0xff, 0xd8, 0xff, 0xdb, 0x00, 0x43, 0x00]);
    bytes.extend_from_slice(&quant);
    bytes.extend_from_slice(&[0xff, 0xc4, 0x00, 0x14, 0x00, 0x01]);
    bytes.extend_from_slice(&[0; 15]);
    bytes.push(0x00);
    bytes.extend_from_slice(&[0xff, 0xc4, 0x00, 0x15, 0x10, 0x00, 0x02]);
    bytes.extend_from_slice(&[0; 14]);
    bytes.extend_from_slice(&[0x00, 0x11]);
    bytes.extend_from_slice(&[
        0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x08, 0x00, 0x08, 0x01, 0x01, 0x11, 0x00, 0xff, 0xda,
        0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x00, 0x33, 0xff, 0xd9,
    ]);
    bytes
}

/// Sixty-four gray blocks, each two zero bits. The frame decodes when the
/// size check is absent, and the pixel buffer is four times the page cap.
fn oversized_jpeg() -> Vec<u8> {
    let mut bytes = DOT.to_vec();
    let sof = bytes
        .windows(2)
        .position(|marker| marker == [0xff, 0xc0])
        .expect("sof");
    bytes[sof + 6] = 0x40;
    bytes[sof + 8] = 0x40;
    let end = bytes
        .windows(2)
        .position(|marker| marker == [0xff, 0xd9])
        .expect("eoi");
    let mut out = bytes[..end - 1].to_vec();
    out.extend_from_slice(&[0; 16]);
    out.extend_from_slice(&[0xff, 0xd9]);
    out
}
