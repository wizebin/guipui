use std::path::Path;

use guipui::event::Direction;
use guipui::geometry::{Point, Rect, Size};

use crate::arrange::{Arranged, Choices, Column, Sorting};
use crate::colors::Painted;
use crate::highlight::{Highlight, Query};
use crate::reveal::Manager;
use crate::tests::support::{Folder, find, read};
use crate::tree::{Kinds, Measure, NO_KIND, NodeIndex, ROOT, Tree};
use crate::treemap::Treemap;
use crate::words;

const APPARENT: Choices =
    Choices { measure: Measure::Apparent, smallest: 0, sorting: Sorting { column: Column::Size, descending: true } };

fn sample() -> (Folder, Tree) {
    let folder = Folder::new();
    folder.file("video/holiday.mp4", 400_000);
    folder.file("video/clip.mp4", 100_000);
    folder.file("code/main.rs", 60_000);
    folder.file("code/target/build.o", 200_000);
    folder.file("code/target/tiny.o", 100);
    folder.file("Readme.md", 40_000);
    let tree = read(&folder.path);
    (folder, tree)
}

fn names(tree: &Tree, nodes: &[NodeIndex]) -> Vec<String> {
    nodes.iter().map(|node| tree.name(*node)).collect()
}

#[test]
fn folders_add_up_what_is_inside_them() {
    let (_folder, tree) = sample();
    let arranged = Arranged::new(&tree, APPARENT);
    assert_eq!(arranged.whole().bytes, 800_100);
    assert_eq!(arranged.whole().files, 6);
    assert_eq!(arranged.size(&tree, find(&tree, "code")), 260_100);
    assert_eq!(names(&tree, arranged.biggest_first(&tree, ROOT)), ["video", "code", "Readme.md"]);
}

#[test]
fn small_files_are_left_out_of_lists_and_totals() {
    let (_folder, tree) = sample();
    let arranged = Arranged::new(&tree, Choices { smallest: 150_000, ..APPARENT });
    assert_eq!((arranged.whole().bytes, arranged.whole().files), (600_000, 2));
    assert_eq!((arranged.ignored.bytes, arranged.ignored.files), (200_100, 4));
    assert_eq!(names(&tree, arranged.in_order(&tree, ROOT)), ["video", "code"]);
    assert_eq!(names(&tree, arranged.in_order(&tree, find(&tree, "code"))), ["target"]);
}

#[test]
fn columns_sort_both_ways() {
    let (_folder, tree) = sample();
    let sorted = |column, descending| {
        let arranged = Arranged::new(&tree, Choices { sorting: Sorting { column, descending }, ..APPARENT });
        names(&tree, arranged.in_order(&tree, ROOT))
    };
    assert_eq!(sorted(Column::Name, false), ["code", "Readme.md", "video"]);
    assert_eq!(sorted(Column::Name, true), ["video", "Readme.md", "code"]);
    assert_eq!(sorted(Column::Size, false), ["Readme.md", "code", "video"]);
    assert_eq!(sorted(Column::Files, true), ["code", "video", "Readme.md"]);
    let sorting = Sorting::default().pressed(Column::Name);
    assert!(!sorting.descending && sorting.pressed(Column::Name).descending);
}

fn lit(tree: &Tree, words: &str, kinds: &[&str]) -> Vec<String> {
    let arranged = Arranged::new(tree, APPARENT);
    let query = Query { words: words.to_owned(), kinds: kinds.iter().map(|kind| Box::from(*kind)).collect() };
    let highlight = Highlight::new(tree, &arranged, &query);
    assert!(highlight.biggest.iter().all(|node| highlight.is_lit(*node)));
    names(tree, &highlight.biggest)
}

#[test]
fn searching_finds_names_folders_and_patterns() {
    let (_folder, tree) = sample();
    assert_eq!(lit(&tree, "MAIN", &[]), ["main.rs"]);
    assert_eq!(lit(&tree, "target", &[]), ["build.o", "tiny.o"], "a folder's name lights what's in it");
    assert_eq!(lit(&tree, "*.MP4", &[]), ["holiday.mp4", "clip.mp4"]);
    assert_eq!(lit(&tree, "?????.o", &[]), ["build.o"]);
    assert_eq!(lit(&tree, "", &["rs", "md"]), ["main.rs", "Readme.md"]);
    assert_eq!(lit(&tree, "code", &["o"]), ["build.o", "tiny.o"]);
    assert_eq!(lit(&tree, "nothing", &[]), Vec::<String>::new());
}

#[test]
fn a_folder_is_lit_by_what_it_holds() {
    let (_folder, tree) = sample();
    let arranged = Arranged::new(&tree, APPARENT);
    let query = Query { words: "main".to_owned(), ..Query::default() };
    let highlight = Highlight::new(&tree, &arranged, &query);
    let is_lit = |inside: &str| highlight.is_lit(find(&tree, inside));
    assert!(is_lit("code") && is_lit("code/main.rs"));
    assert!(!is_lit("video") && !is_lit("code/target"));
}

#[test]
fn kinds_come_from_the_ends_of_names() {
    let mut kinds = Kinds::new();
    let mut of = |name: &str| {
        let place = kinds.of_name(name.as_bytes());
        kinds.names[usize::from(place)].to_string()
    };
    assert_eq!(of("photo.JPG"), "jpg");
    assert_eq!(of("archive.tar.gz"), "gz");
    for name in [".profile", "Makefile", "library.so.6", "ends.", "a.long-ending", "a.far too long to be one"] {
        assert_eq!(of(name), "", "{name}");
    }
    assert_eq!(kinds.place(""), NO_KIND);
}

fn covers(map: &Treemap) -> f32 {
    map.tiles.iter().map(|tile| tile.rect.width * tile.rect.height).sum()
}

#[test]
fn areas_follow_sizes_and_fill_the_map() {
    let (_folder, tree) = sample();
    let arranged = Arranged::new(&tree, APPARENT);
    let video = find(&tree, "video");
    let map = Treemap::new(&tree, &arranged, video, Size::new(500.0, 300.0));
    assert!((covers(&map) - 150_000.0).abs() < 10.0);
    let area = |inside: &str| {
        let rect = map.rect_of(&tree, find(&tree, inside)).expect("it's there");
        rect.width * rect.height
    };
    assert!((area("video/holiday.mp4") / area("video/clip.mp4") - 4.0).abs() < 0.01);
}

#[test]
fn tiles_stay_inside_and_never_overlap() {
    let (_folder, tree) = sample();
    let arranged = Arranged::new(&tree, APPARENT);
    let map = Treemap::new(&tree, &arranged, ROOT, Size::new(700.0, 420.0));
    let whole = Rect::new(-0.01, -0.01, 700.02, 420.02);
    for (place, tile) in map.tiles.iter().enumerate() {
        assert!(whole.contains(Point::new(tile.rect.x, tile.rect.y)));
        assert!(tile.rect.right() <= whole.right() && tile.rect.bottom() <= whole.bottom());
        for other in &map.tiles[place + 1..] {
            let shared = tile.rect.intersect(&other.rect);
            assert!(shared.width.min(shared.height) < 0.01, "{tile:?} {other:?}");
        }
    }
    assert_eq!(map.frames.len(), 3);
}

#[test]
fn pressing_finds_the_tile_and_steps_move_between_them() {
    let (_folder, tree) = sample();
    let arranged = Arranged::new(&tree, APPARENT);
    let map = Treemap::new(&tree, &arranged, ROOT, Size::new(700.0, 420.0));
    let holiday = find(&tree, "video/holiday.mp4");
    let rect = map.rect_of(&tree, holiday).expect("it's there");
    assert_eq!(map.at(rect.center()), Some((holiday, rect)));
    let frame = map.frames.iter().find(|frame| frame.node == find(&tree, "code")).expect("it has room for a name");
    assert_eq!(map.at(frame.header().center()).map(|(node, _)| node), Some(frame.node));
    let ways = [Direction::Left, Direction::Right, Direction::Up, Direction::Down];
    let next: Vec<NodeIndex> = ways.into_iter().filter_map(|way| map.beside(rect, way)).collect();
    assert!(!next.is_empty() && !next.contains(&holiday));
}

#[test]
fn many_tiny_files_become_one_tile() {
    let folder = Folder::new();
    folder.file("big.bin", 3_000_000);
    for number in 0..500 {
        folder.file(&format!("tiny/{number}.txt"), 10);
    }
    let tree = read(&folder.path);
    let arranged = Arranged::new(&tree, APPARENT);
    let map = Treemap::new(&tree, &arranged, ROOT, Size::new(200.0, 100.0));
    assert!(map.tiles.len() < 5, "{}", map.tiles.len());
    let tiny = find(&tree, "tiny/7.txt");
    assert!(map.rect_of(&tree, tiny).is_some(), "it's found where its folder is");
}

#[test]
fn a_kind_keeps_its_colour() {
    let (folder, tree) = sample();
    let mut painted = Painted::default();
    painted.follow(&tree, &Arranged::new(&tree, APPARENT));
    let before = painted.slot("rs");
    assert!(before.is_some() && before != painted.slot("mp4"));
    folder.file("huge.zip", 5_000_000);
    let after = read(&folder.path);
    painted.follow(&after, &Arranged::new(&after, APPARENT));
    assert_eq!(painted.slot("rs"), before);
    assert!(painted.slot("zip").is_some());
}

#[test]
fn showing_a_file_passes_its_path_as_it_is() {
    let path = Path::new("/made up/$(touch x); & \"quoted\", name.txt");
    let (program, arguments) = Manager::Finder.arguments(path);
    assert_eq!((program, arguments), ("/usr/bin/open", vec!["-R".into(), path.into()]));
    let (program, arguments) = Manager::Explorer.arguments(Path::new("C:\\made up, too\\it.txt"));
    assert_eq!(program, "explorer.exe");
    assert_eq!(arguments, ["/select,", "\"C:\\made up, too\\it.txt\""]);
    let (_, arguments) = Manager::Files.arguments(Path::new("/made/up.txt"));
    assert_eq!(arguments, ["/made"]);
}

#[test]
fn amounts_read_well() {
    assert_eq!(words::count(1_234_567), "1,234,567");
    assert_eq!(words::count(12), "12");
    assert_eq!(words::size(999), "999 B");
    if cfg!(not(windows)) {
        assert_eq!(words::size(1_500), "1.5 KB");
        assert_eq!(words::size(999_950), "1.0 MB");
        assert_eq!(words::size(31_000_000_000), "31 GB");
    }
    assert_eq!(words::share(1, 1_000_000), "<0.1%");
    assert_eq!(words::age(1000, 1000 + 3 * 86_400), "3 days");
    assert_eq!(words::ago(0, 1000), "unknown");
}
