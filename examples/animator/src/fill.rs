use crate::raster::{Flat, Pixel, Raster, ink, over, place_in_tile};

const OUTSIDE: u8 = 0;
const INSIDE: u8 = 1;
const EDGE: u8 = 2;

fn alike(first: Pixel, second: Pixel, tolerance: u8) -> bool {
    first.iter().zip(second).all(|(mine, theirs)| mine.abs_diff(theirs) <= tolerance)
}

fn region(seen: &Flat, (x, y): (u32, u32), tolerance: u8) -> Vec<u8> {
    let (width, height) = (seen.width as usize, seen.height as usize);
    let wanted = seen.pixels[y as usize * width + x as usize];
    let mut marks = vec![OUTSIDE; width * height];
    let mut waiting = vec![(x as usize, y as usize)];
    while let Some((x, y)) = waiting.pop() {
        let row = y * width;
        let open = |marks: &[u8], x: usize, row: usize| {
            marks[row + x] == OUTSIDE && alike(seen.pixels[row + x], wanted, tolerance)
        };
        if !open(&marks, x, row) {
            continue;
        }
        let left = (0..x).rev().take_while(|x| open(&marks, *x, row)).last().unwrap_or(x);
        let right = (x + 1..width).take_while(|x| open(&marks, *x, row)).last().unwrap_or(x);
        marks[row + left..=row + right].fill(INSIDE);
        for next in [y.checked_sub(1), (y + 1 < height).then_some(y + 1)].into_iter().flatten() {
            let row = next * width;
            let mut was_open = false;
            for x in left..=right {
                let is_open = open(&marks, x, row);
                if is_open && !was_open {
                    waiting.push((x, next));
                }
                was_open = is_open;
            }
        }
    }
    marks
}

fn mark_edges(marks: &mut [u8], width: usize) {
    for index in 0..marks.len() {
        if marks[index] != OUTSIDE {
            continue;
        }
        let x = index % width;
        let beside = [
            (x > 0).then(|| index - 1),
            (x + 1 < width).then_some(index + 1),
            index.checked_sub(width),
            Some(index + width),
        ];
        if beside.into_iter().flatten().any(|near| marks.get(near) == Some(&INSIDE)) {
            marks[index] = EDGE;
        }
    }
}

pub fn fill(layer: &Raster, seen: &Flat, at: (u32, u32), color: [u8; 3], opacity: u8, tolerance: u8) -> Option<Raster> {
    if at.0 >= seen.width || at.1 >= seen.height {
        return None;
    }
    let mut marks = region(seen, at, tolerance);
    mark_edges(&mut marks, seen.width as usize);
    let paint = ink(color, opacity);
    let mut filled = layer.clone();
    for index in 0..layer.tiling.count() {
        let area = layer.tiling.area(index);
        let marked = |x: i32, y: i32| marks[y as usize * seen.width as usize + x as usize];
        let places = || (area.top..area.bottom).flat_map(move |y| (area.left..area.right).map(move |x| (x, y)));
        if places().all(|(x, y)| marked(x, y) == OUTSIDE) {
            continue;
        }
        let tile = filled.tile_mut(index);
        for (x, y) in places() {
            let pixel = &mut tile[place_in_tile(x, y)];
            match marked(x, y) {
                INSIDE => *pixel = over(paint, *pixel),
                EDGE => *pixel = over(*pixel, paint),
                _ => {}
            }
        }
    }
    (filled != *layer).then_some(filled)
}
