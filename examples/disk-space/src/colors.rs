use std::collections::{HashMap, HashSet};

use guipui::paint::Color;
use guipui_widgets::theme::Theme;

use crate::arrange::Arranged;
use crate::highlight::Highlight;
use crate::tree::{NO_KIND, Tree};
use crate::treemap::{Tile, Treemap};

pub const HUES: usize = 8;
const FADED: f32 = 0.86;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub theme: Theme,
    pub hues: [Color; HUES],
    pub other: Color,
    pub gap: Color,
    pub frames: [Color; 2],
    pub is_dark: bool,
}

pub const DARK: Look = Look {
    theme: Theme::DARK,
    hues: [
        Color::hex(0x33_8ced),
        Color::hex(0xe7_6624),
        Color::hex(0x00_a888),
        Color::hex(0xd2_8e05),
        Color::hex(0xe2_4d8b),
        Color::hex(0x0a_ac23),
        Color::hex(0x98_87ef),
        Color::hex(0xeb_6263),
    ],
    other: Color::hex(0x7f_8799),
    gap: Color::hex(0x0a_0e18),
    frames: [Color::hex(0x27_3250), Color::hex(0x1c_2540)],
    is_dark: true,
};

pub const LIGHT: Look = Look {
    theme: Theme::LIGHT,
    hues: [
        Color::hex(0x25_7de0),
        Color::hex(0xf4_7230),
        Color::hex(0x00_b894),
        Color::hex(0xf2_a600),
        Color::hex(0xee_7fac),
        Color::hex(0x00_8a17),
        Color::hex(0x6a_4ce2),
        Color::hex(0xec_4647),
    ],
    other: Color::hex(0x9a_a1b0),
    gap: Color::hex(0xc4_cad6),
    frames: [Color::hex(0xdd_e2ec), Color::hex(0xec_eff5)],
    is_dark: false,
};

impl Look {
    pub fn hue(&self, slot: Option<u8>) -> Color {
        slot.map_or(self.other, |slot| self.hues[usize::from(slot) % HUES])
    }

    fn faded(&self, color: Color) -> Color {
        color.mix(self.theme.surface.mix(self.other, 0.22), FADED)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Painted(HashMap<Box<str>, u8>);

impl Painted {
    pub fn follow(&mut self, tree: &Tree, arranged: &Arranged) {
        let bytes = |place: usize| arranged.kinds[place].bytes;
        let mut by_size: Vec<usize> = (0..tree.kinds.len()).collect();
        by_size.retain(|place| *place != usize::from(NO_KIND) && bytes(*place) > 0);
        by_size.sort_unstable_by_key(|place| std::cmp::Reverse(bytes(*place)));
        let there: HashSet<&str> = tree.kinds.iter().map(|kind| &**kind).collect();
        self.0.retain(|kind, _| there.contains(&**kind));
        let taken: HashSet<u8> = self.0.values().copied().collect();
        let free = (0..HUES as u8).filter(|slot| !taken.contains(slot));
        let waiting = by_size.into_iter().filter(|place| !self.0.contains_key(&tree.kinds[*place]));
        let given: Vec<(Box<str>, u8)> = waiting.map(|place| tree.kinds[place].clone()).zip(free).collect();
        self.0.extend(given);
    }

    pub fn slot(&self, kind: &str) -> Option<u8> {
        self.0.get(kind).copied()
    }
}

fn is_lit(tree: &Tree, arranged: &Arranged, highlight: &Highlight, tile: &Tile) -> bool {
    let drawn_here = || &arranged.biggest_first(tree, tile.node)[tile.apart as usize..];
    match tile.apart {
        0 => highlight.is_lit(tile.node),
        _ => highlight.is_lit(tile.node) && drawn_here().iter().any(|child| highlight.is_lit(*child)),
    }
}

pub fn of_tiles(
    look: &Look,
    tree: &Tree,
    arranged: &Arranged,
    painted: &Painted,
    highlight: Option<&Highlight>,
    map: &Treemap,
) -> Vec<[f32; 3]> {
    let hues: Vec<Color> = tree.kinds.iter().map(|kind| look.hue(painted.slot(kind))).collect();
    let color = |tile: &Tile| {
        let hue = hues[usize::from(tree.node(tile.colored_by).kind)];
        let shown = if highlight.is_none_or(|highlight| is_lit(tree, arranged, highlight, tile)) {
            hue
        } else {
            look.faded(hue)
        };
        [shown.red, shown.green, shown.blue]
    };
    map.tiles.iter().map(color).collect()
}
