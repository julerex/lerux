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
fn progressive_jpeg_is_rejected() {
    let mut bytes = DOT.to_vec();
    let sof = bytes
        .windows(2)
        .position(|marker| marker == [0xff, 0xc0])
        .expect("sof");
    bytes[sof + 1] = 0xc2;
    assert_eq!(decode_jpeg(&bytes).err(), Some(JpegError::Unsupported));
}
