use crate::raster::Flat;

pub fn nv12(frame: &Flat) -> Vec<u8> {
    let (width, height) = (frame.width as usize, frame.height as usize);
    let channels = |x: usize, y: usize| {
        let [red, green, blue, _] = frame.pixels[y * width + x].map(f32::from);
        [red, green, blue]
    };
    let bright = |[red, green, blue]: [f32; 3]| 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    let mut out = Vec::with_capacity(width * height * 3 / 2);
    for y in 0..height {
        out.extend((0..width).map(|x| (16.0 + bright(channels(x, y)) * 219.0 / 255.0).round() as u8));
    }
    for y in (0..height).step_by(2) {
        for x in (0..width).step_by(2) {
            let block = [channels(x, y), channels(x + 1, y), channels(x, y + 1), channels(x + 1, y + 1)];
            let mean: [f32; 3] =
                std::array::from_fn(|channel| block.iter().map(|pixel| pixel[channel]).sum::<f32>() / 4.0);
            let light = bright(mean);
            let difference = |channel: f32, spread: f32| {
                (128.0 + (channel - light) / spread * 224.0 / 255.0).round().clamp(16.0, 240.0) as u8
            };
            out.extend([difference(mean[2], 1.8556), difference(mean[0], 1.5748)]);
        }
    }
    out
}
