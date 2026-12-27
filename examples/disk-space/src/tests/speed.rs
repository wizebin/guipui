use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use guipui::geometry::{Point, Size};
use guipui::paint::Color;
use guipui::paint::canvas::Canvas;

use crate::app::Msg;
use crate::arrange::{Arranged, Choices, Column, Sorting};
use crate::highlight::{Highlight, Query};
use crate::privacy::Privacy;
use crate::scan::{Progress, scan};
use crate::shade::{Shading, shade};
use crate::tests::support::Driver;
use crate::tree::{Folder, NOT_A_FOLDER, Node, ROOT, Tree};
use crate::treemap::Treemap;

fn timed<Made>(name: &str, mut work: impl FnMut() -> Made) -> Made {
    let mut best = f64::INFINITY;
    let mut made = None;
    for _ in 0..5 {
        let started = Instant::now();
        made = Some(work());
        best = best.min(started.elapsed().as_secs_f64() * 1000.0);
    }
    println!("{name:<42} {best:9.2} ms");
    made.expect("it ran")
}

fn made_up(files: usize) -> Tree {
    let mut tree = Tree { root: PathBuf::from("/made-up"), kinds: vec!["".into(), "rs".into()], ..Tree::default() };
    let mut seed = 7_u64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    tree.nodes.push(Node::new(0, 0, 0, 0, 0));
    tree.folders.push(Folder { node: ROOT, ..Folder::default() });
    let mut at = 0;
    while tree.nodes.len() < files {
        let inside = if at == 0 { 40 } else { 4 + random() % 16 };
        tree.folders[at].first = tree.nodes.len() as u32;
        tree.folders[at].count = inside as u32;
        for place in 0..inside {
            let is_folder = at == 0 || place < 2;
            let folder = if is_folder { tree.folders.len() as u32 } else { NOT_A_FOLDER };
            let name = format!("entry-{:012x}.rs", random() % (1 << 48));
            let mut node = Node::new(at as u32, folder, tree.names.len() as u32, name.len(), 1);
            tree.names.extend_from_slice(name.as_bytes());
            if is_folder {
                tree.folders.push(Folder { node: tree.nodes.len() as u32, ..Folder::default() });
            } else {
                node.disk = (4096 << (random() % 12)) * (1 + random() % 4);
                node.apparent = node.disk - 100;
            }
            tree.nodes.push(node);
        }
        at += 1;
    }
    tree.changed = vec![0; tree.nodes.len()];
    tree
}

fn at_work(folder: &Path) {
    let mut driver = Driver::reading(folder);
    timed("reload, until it shows", || driver.send(Msg::Reload));
    let inside = driver.loaded().arranged.biggest_first(&driver.loaded().tree, ROOT)[0];
    let words = format!("read {} again", driver.loaded().tree.name(inside));
    timed(&words, || driver.send(Msg::Rescan(inside)));
    let mut step = 0.0;
    timed("move the pointer over the map", || {
        step += 40.0;
        driver.send(Msg::PointAt(Some(Point::new(300.0 + step, 300.0))));
    });
    timed("press the map", || {
        step += 40.0;
        driver.send(Msg::PressMap(Point::new(step, 200.0)));
    });
    timed("search, until it shows", || driver.send(Msg::Search("lib".to_owned())));
}

fn work_with(tree: &Tree) {
    println!("{} files, {} folders", tree.file_count(), tree.folders.len());
    let arranged = timed("arrange", || Arranged::new(tree, Choices::default()));
    let by_name = Sorting { column: Column::Name, descending: false };
    timed("arrange by name", || Arranged::new(tree, Choices { sorting: by_name, ..Choices::default() }));
    let query = Query { words: "ab1".to_owned(), ..Query::default() };
    timed("search", || Highlight::new(tree, &arranged, &query));
    let per_million = |bytes: usize| bytes as f64 / tree.nodes.len() as f64;
    println!("tree {:.1} MB per million entries", per_million(tree.bytes_in_memory()));
    println!("arranged {:.1} MB per million entries", per_million(arranged.bytes_in_memory()));
    let size = Size::new(1440.0, 900.0);
    let map = Arc::new(timed("lay out the treemap at 1440x900", || Treemap::new(tree, &arranged, ROOT, size)));
    println!("{} tiles, {} frames", map.tiles.len(), map.frames.len());
    let colors = Arc::new(vec![[0.2, 0.5, 0.9]; map.tiles.len()]);
    let shading = Shading { map, colors, gap: Color::BLACK, frames: [Color::BLACK; 2] };
    timed("shade 1440x900 pixels", || Canvas::new(1440, 900).draw(|painter| shade(painter, &shading)));
    let map = Arc::new(Treemap::new(tree, &arranged, ROOT, Size::new(2880.0, 1800.0)));
    let colors = Arc::new(vec![[0.2, 0.5, 0.9]; map.tiles.len()]);
    let shading = Shading { map, colors, ..shading };
    timed("shade 2880x1800 pixels", || Canvas::new(2880, 1800).draw(|painter| shade(painter, &shading)));
}

#[test]
#[ignore = "a measurement"]
fn speed_of_reading() {
    let folder = std::env::var_os("DISK_SPACE_MEASURE").map_or_else(std::env::temp_dir, PathBuf::from);
    if std::env::var_os("DISK_SPACE_MEASURE").is_none() {
        println!("set DISK_SPACE_MEASURE to a folder to read");
        return;
    }
    let mut last = None;
    for threads in [1, 2, 4, 6, 8, 12, 16] {
        let read = || scan(&folder, &Privacy::open(), &Progress::default(), threads).expect("it can be read");
        let tree = timed(&format!("read with {threads} threads"), read);
        last = Some(tree);
    }
    work_with(&last.expect("it was read"));
    at_work(&folder);
}

#[test]
#[ignore = "a measurement"]
fn speed_with_a_large_tree() {
    work_with(&made_up(2_000_000));
}
