use guipui::paint::image::Pixmap;

use crate::display::PixelRect;

pub fn blank(width: u32, height: u32) -> Pixmap {
    Pixmap::picture(width, height, vec![0; width as usize * height as usize * 4])
}

fn row(picture: &Pixmap, x: u32, y: u32, width: u32) -> std::ops::Range<usize> {
    let start = (y as usize * picture.width as usize + x as usize) * 4;
    start..start + width as usize * 4
}

pub fn crop(picture: &Pixmap, area: &PixelRect) -> Option<Pixmap> {
    let within = |at: u32, length: u32, most: u32| at.checked_add(length).is_some_and(|end| end <= most);
    if !within(area.x, area.width, picture.width) || !within(area.y, area.height, picture.height) {
        return None;
    }
    let mut data = Vec::with_capacity(area.width as usize * area.height as usize * 4);
    for y in area.y..area.y + area.height {
        data.extend_from_slice(&picture.data[row(picture, area.x, y, area.width)]);
    }
    Some(Pixmap::picture(area.width, area.height, data))
}

pub fn paste(onto: &mut Pixmap, picture: &Pixmap, left: u32, top: u32) {
    let width = picture.width.min(onto.width.saturating_sub(left));
    let height = picture.height.min(onto.height.saturating_sub(top));
    for y in 0..height {
        let to = row(onto, left, top + y, width);
        onto.data[to].copy_from_slice(&picture.data[row(picture, 0, y, width)]);
    }
}

pub fn stretch(picture: Pixmap, width: u32, height: u32) -> Pixmap {
    if (picture.width, picture.height) == (width, height) || picture.width == 0 || picture.height == 0 {
        return picture;
    }
    let span = |at: u32, length: u32, from: u32| {
        let start = u64::from(at) * u64::from(from) / u64::from(length);
        let end = (u64::from(at + 1) * u64::from(from)).div_ceil(u64::from(length));
        let first = (start as usize).min(from as usize - 1);
        first..if from <= length { first + 1 } else { end as usize }
    };
    let mut data = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        let rows = span(y, height, picture.height);
        for x in 0..width {
            let columns = span(x, width, picture.width);
            let mut sum = [0_u32; 4];
            for row in rows.clone() {
                for column in columns.clone() {
                    let at = (row * picture.width as usize + column) * 4;
                    for (total, channel) in sum.iter_mut().zip(&picture.data[at..at + 4]) {
                        *total += u32::from(*channel);
                    }
                }
            }
            let count = (rows.len() * columns.len()) as u32;
            data.extend(sum.map(|total| ((total + count / 2) / count) as u8));
        }
    }
    Pixmap::picture(width, height, data)
}

pub fn fitted(picture: Pixmap, wide: u32, tall: u32) -> Pixmap {
    let ratio = (wide as f32 / picture.width.max(1) as f32).min(tall as f32 / picture.height.max(1) as f32).min(1.0);
    let side = |length: u32| ((length as f32 * ratio).round() as u32).max(1);
    let (width, height) = (side(picture.width), side(picture.height));
    stretch(picture, width, height)
}

#[cfg(test)]
mod tests {
    use guipui::paint::image::Pixmap;

    use super::{crop, fitted, stretch};
    use crate::display::PixelRect;

    fn checks(width: u32, height: u32) -> Pixmap {
        let shade =
            |at: u32| if (at % width + at / width).is_multiple_of(2) { [0, 0, 0, 255] } else { [200, 100, 50, 255] };
        Pixmap::picture(width, height, (0..width * height).flat_map(shade).collect())
    }

    #[test]
    fn shrinking_averages_and_growing_keeps_edges() {
        let small = stretch(checks(4, 4), 2, 2);
        assert_eq!(small.pixel(0, 0), [100, 50, 25, 255]);
        let large = stretch(checks(2, 2), 4, 4);
        assert_eq!(large.pixel(1, 1), [0, 0, 0, 255]);
        assert_eq!(large.pixel(2, 1), [200, 100, 50, 255]);
    }

    #[test]
    fn cropping_outside_gives_nothing() {
        assert!(crop(&checks(4, 4), &PixelRect { x: 2, y: 2, width: 3, height: 1 }).is_none());
        assert!(crop(&checks(4, 4), &PixelRect { x: u32::MAX, y: 0, width: 3, height: 1 }).is_none());
    }

    #[test]
    fn fitting_keeps_the_shape() {
        let fitted_picture = fitted(checks(400, 100), 100, 100);
        assert_eq!((fitted_picture.width, fitted_picture.height), (100, 25));
        let small = fitted(checks(4, 2), 100, 100);
        assert_eq!((small.width, small.height), (4, 2));
    }
}
