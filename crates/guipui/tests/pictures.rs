use guipui::paint::image::Pixmap;
use png::{BitDepth, ColorType};

fn encoded(color: ColorType, depth: BitDepth, data: &[u8], palette: Option<(&[u8], &[u8])>) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
    encoder.set_color(color);
    encoder.set_depth(depth);
    if let Some((colors, alphas)) = palette {
        encoder.set_palette(colors.to_vec());
        encoder.set_trns(alphas.to_vec());
    }
    encoder.write_header().unwrap().write_image_data(data).unwrap();
    bytes
}

#[test]
fn every_kind_of_png_loads() {
    let decoded = |bytes: Vec<u8>| Pixmap::decode_png(&bytes).unwrap().data;
    let eight = BitDepth::Eight;
    let full = [10, 20, 30, 255, 40, 50, 60, 255];
    assert_eq!(decoded(encoded(ColorType::Rgba, eight, &full, None)), full);
    assert_eq!(decoded(encoded(ColorType::Rgb, eight, &[10, 20, 30, 40, 50, 60], None)), full);
    let gray = [7, 7, 7, 255, 9, 9, 9, 255];
    assert_eq!(decoded(encoded(ColorType::Grayscale, eight, &[7, 9], None)), gray);
    assert_eq!(decoded(encoded(ColorType::GrayscaleAlpha, eight, &[7, 1, 9, 2], None)), [7, 7, 7, 1, 9, 9, 9, 2]);
    let palette = Some((&[10, 20, 30, 40, 50, 60][..], &[255, 128][..]));
    let seen = [10, 20, 30, 255, 40, 50, 60, 128];
    assert_eq!(decoded(encoded(ColorType::Indexed, eight, &[0, 1], palette)), seen);
    assert_eq!(decoded(encoded(ColorType::Indexed, BitDepth::One, &[0b0100_0000], palette)), seen);
    assert_eq!(
        decoded(encoded(ColorType::Rgb, BitDepth::Sixteen, &[10, 0, 20, 0, 30, 0, 40, 0, 50, 0, 60, 0], None)),
        full
    );
}
