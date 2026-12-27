use guipui::event::Direction;
use guipui::geometry::{Point, Rect, Size};

use crate::arrange::Arranged;
use crate::tree::{NodeIndex, Tree};

const SMALLEST_AREA: f32 = 1.5;
const SMALLEST_SIDE: f32 = 1.0;
const FILE_RIDGE: f32 = 0.26;
const FOLDER_RIDGE: f32 = 0.1;
const RIDGE_FADES: f32 = 0.8;
pub const HEADER: f32 = 20.0;
const FRAMED_DEPTH: usize = 2;
const FRAMED_SIZE: Size = Size::new(84.0, 56.0);
const FRAME_GAP: f32 = 2.0;
const LABELLED_SIZE: Size = Size::new(76.0, 26.0);
const MOST_LABELLED: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cushion {
    pub linear: Point,
    pub square: Point,
}

impl Cushion {
    fn over(mut self, rect: &Rect, height: f32) -> Cushion {
        if rect.width > 0.0 {
            self.linear.x += 4.0 * height * (rect.x + rect.right()) / rect.width;
            self.square.x -= 4.0 * height / rect.width;
        }
        if rect.height > 0.0 {
            self.linear.y += 4.0 * height * (rect.y + rect.bottom()) / rect.height;
            self.square.y -= 4.0 * height / rect.height;
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub rect: Rect,
    pub node: NodeIndex,
    pub colored_by: NodeIndex,
    pub apart: u32,
    pub cushion: Cushion,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub rect: Rect,
    pub node: NodeIndex,
    pub depth: usize,
}

impl Frame {
    pub fn header(&self) -> Rect {
        Rect::new(self.rect.x, self.rect.y, self.rect.width, HEADER)
    }
}

#[derive(Debug, Default)]
pub struct Treemap {
    pub size: Size,
    pub folder: NodeIndex,
    pub tiles: Vec<Tile>,
    pub frames: Vec<Frame>,
    folders: Vec<(NodeIndex, Rect)>,
    pub labelled: Vec<usize>,
}

struct Waiting {
    node: NodeIndex,
    rect: Rect,
    depth: usize,
    cushion: Cushion,
    height: f32,
}

impl Treemap {
    pub fn new(tree: &Tree, arranged: &Arranged, folder: NodeIndex, size: Size) -> Treemap {
        let mut map = Treemap { size, folder, ..Treemap::default() };
        let rect = Rect::new(0.0, 0.0, size.width, size.height);
        if rect.is_empty() || arranged.size(tree, folder) == 0 {
            return map;
        }
        let first = Waiting { node: folder, rect, depth: 0, cushion: Cushion::default(), height: FOLDER_RIDGE };
        let mut waiting = vec![first];
        while let Some(next) = waiting.pop() {
            map.place(tree, arranged, next, &mut waiting);
        }
        map.label(tree);
        map
    }

    fn label(&mut self, tree: &Tree) {
        let has_room = |tile: &Tile| tile.rect.width >= LABELLED_SIZE.width && tile.rect.height >= LABELLED_SIZE.height;
        let named = |tile: &Tile| has_room(tile) && !tree.node(tile.node).is_folder();
        self.labelled = (0..self.tiles.len()).filter(|place| named(&self.tiles[*place])).collect();
        let area = |place: usize| self.tiles[place].rect.width * self.tiles[place].rect.height;
        self.labelled.sort_by(|one, other| area(*other).total_cmp(&area(*one)));
        self.labelled.truncate(MOST_LABELLED);
    }

    fn place(&mut self, tree: &Tree, arranged: &Arranged, next: Waiting, waiting: &mut Vec<Waiting>) {
        let Waiting { node, mut rect, depth, cushion, height } = next;
        let whole = |colored_by: NodeIndex| Tile { rect, node, colored_by, apart: 0, cushion };
        if !tree.node(node).is_folder() {
            self.tiles.push(whole(node));
            return;
        }
        let too_small = rect.width.min(rect.height) < SMALLEST_SIDE || rect.width * rect.height < SMALLEST_AREA * 2.0;
        if too_small {
            self.tiles.push(whole(biggest_file(tree, arranged, node)));
            return;
        }
        self.folders.push((node, rect));
        let framed = (1..=FRAMED_DEPTH).contains(&depth);
        if framed && rect.width >= FRAMED_SIZE.width && rect.height >= FRAMED_SIZE.height {
            self.frames.push(Frame { rect, node, depth });
            let sides = FRAME_GAP * 2.0;
            rect = Rect::new(rect.x + FRAME_GAP, rect.y + HEADER, rect.width - sides, rect.height - HEADER - FRAME_GAP);
        }
        let children = arranged.biggest_first(tree, node);
        let scale = f64::from(rect.width) * f64::from(rect.height) / arranged.size(tree, node).max(1) as f64;
        let area = |child: NodeIndex| (arranged.size(tree, child) as f64 * scale) as f32;
        let alone = children.len() == 1;
        let mut left = rect;
        let mut at = 0;
        while at < children.len() {
            let biggest = area(children[at]);
            if biggest <= 0.0 {
                break;
            }
            if biggest < SMALLEST_AREA {
                let colored_by = biggest_file(tree, arranged, children[at]);
                let cushion = cushion.over(&left, FILE_RIDGE);
                self.tiles.push(Tile { rect: left, node, colored_by, apart: at as u32, cushion });
                break;
            }
            let side = left.width.min(left.height);
            let (count, sum) = best_row(children[at..].iter().map(|child| area(*child)), side);
            let last = at + count == children.len();
            let beside = left.width >= left.height;
            let length = if beside { left.width } else { left.height };
            let thickness = if last { length } else { (sum / side).min(length) };
            let mut along = 0.0;
            for child in &children[at..at + count] {
                let share = area(*child) / sum * side;
                let rect = match beside {
                    true => Rect::new(left.x, left.y + along, thickness, share),
                    false => Rect::new(left.x + along, left.y, share, thickness),
                };
                along += share;
                let own = if tree.node(*child).is_folder() { height } else { FILE_RIDGE };
                let cushion = if alone && tree.node(*child).is_folder() { cushion } else { cushion.over(&rect, own) };
                let height = if alone { height } else { height * RIDGE_FADES };
                waiting.push(Waiting { node: *child, rect, depth: depth + 1, cushion, height });
            }
            left = match beside {
                true => Rect::new(left.x + thickness, left.y, left.width - thickness, left.height),
                false => Rect::new(left.x, left.y + thickness, left.width, left.height - thickness),
            };
            at += count;
        }
    }

    pub fn at(&self, point: Point) -> Option<(NodeIndex, Rect)> {
        let on_tile = self.tiles.iter().find(|tile| tile.rect.contains(point)).map(|tile| (tile.node, tile.rect));
        let frame = || self.frames.iter().filter(|frame| frame.rect.contains(point)).max_by_key(|frame| frame.depth);
        on_tile.or_else(|| frame().map(|frame| (frame.node, frame.rect)))
    }

    pub fn rect_of(&self, tree: &Tree, node: NodeIndex) -> Option<Rect> {
        if node == self.folder {
            return Some(Rect::new(0.0, 0.0, self.size.width, self.size.height));
        }
        tree.upward(node).take_while(|at| *at != self.folder).find_map(|at| {
            let folder = self.folders.iter().find(|(folder, _)| *folder == at).map(|(_, rect)| *rect);
            folder.or_else(|| self.tiles.iter().find(|tile| tile.node == at).map(|tile| tile.rect))
        })
    }

    pub fn beside(&self, from: Rect, direction: Direction) -> Option<NodeIndex> {
        let middle = from.center();
        let (across, down) = match direction {
            Direction::Left => (-1.0, 0.0),
            Direction::Right => (1.0, 0.0),
            Direction::Up => (0.0, -1.0),
            Direction::Down => (0.0, 1.0),
        };
        let edge = Point::new(middle.x + across * from.width * 0.5, middle.y + down * from.height * 0.5);
        let reach = HEADER * FRAMED_DEPTH as f32 + FRAME_GAP * 4.0;
        (1..=reach as usize).find_map(|step| {
            let point = Point::new(edge.x + across * step as f32, edge.y + down * step as f32);
            self.tiles.iter().find(|tile| tile.rect.contains(point)).map(|tile| tile.node)
        })
    }
}

fn biggest_file(tree: &Tree, arranged: &Arranged, node: NodeIndex) -> NodeIndex {
    let mut at = node;
    while let Some(biggest) = arranged.biggest_first(tree, at).first() {
        at = *biggest;
    }
    at
}

fn best_row(areas: impl Iterator<Item = f32>, side: f32) -> (usize, f32) {
    let (mut count, mut sum, mut first, mut worst) = (0, 0.0, 0.0, f32::INFINITY);
    for area in areas {
        if count == 0 {
            first = area;
        }
        let longer = sum + area;
        let squared = longer * longer;
        let sides = side * side;
        let worse = (sides * first / squared).max(squared / (sides * area.max(f32::MIN_POSITIVE)));
        if count > 0 && worse > worst {
            break;
        }
        (count, sum, worst) = (count + 1, longer, worse);
    }
    (count, sum)
}
