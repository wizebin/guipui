use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use crate::arrange::{Arranged, Choices};
#[cfg(target_os = "macos")]
use crate::listing::{Entry, macos, portable};
use crate::privacy::Privacy;
use crate::scan::{Progress, Stopped, scan};
use crate::tests::support::{Folder, find, read};
use crate::tree::{Measure, ROOT, Skipped, Tree};

fn contents(tree: &Tree) -> BTreeMap<String, (u64, u64, bool, u32, String)> {
    let about = |node: u32| {
        let own = tree.node(node);
        let kind = tree.kinds[usize::from(own.kind)].to_string();
        (own.disk, own.apparent, own.counted_elsewhere(), tree.changed[node as usize], kind)
    };
    (0..tree.nodes.len() as u32).map(|node| (tree.path_from_root(node), about(node))).collect()
}

fn whole(tree: &Tree, measure: Measure) -> u64 {
    Arranged::new(tree, Choices { measure, ..Choices::default() }).whole().bytes
}

fn varied() -> Folder {
    let folder = Folder::new();
    folder.file("notes.txt", 1200);
    folder.file("empty", 0);
    folder.file("source/main.rs", 9000);
    folder.file("source/deep/er/library.rs", 70_000);
    folder.file("source/deep/Ünïcode name.TXT", 5000);
    folder.hollow("hollow.img", 40_000_000);
    symlink("notes.txt", folder.path.join("shortcut")).expect("links can be made");
    fs::hard_link(folder.path.join("notes.txt"), folder.path.join("source/again.txt")).expect("links can be made");
    folder
}

#[cfg(target_os = "macos")]
#[test]
fn the_fast_listing_agrees_with_the_ordinary_one() {
    let folder = varied();
    for inside in ["", "source", "source/deep"] {
        let path = folder.path.join(inside);
        let (mut fast, mut ordinary) = (BTreeMap::new(), BTreeMap::new());
        let note = |entry: Entry| (entry.name.to_owned(), format!("{:?}", Entry { device: 0, ..entry }));
        macos::Lister::default().list(&path, &mut |entry| fast.extend([note(entry)])).expect("it lists");
        portable::Lister::default().list(&path, &mut |entry| ordinary.extend([note(entry)])).expect("it lists");
        let folders_have_no_size = |listed: BTreeMap<_, String>| -> Vec<String> {
            listed.into_values().filter(|entry| !entry.contains("kind: Folder")).collect()
        };
        assert_eq!(fast.keys().collect::<Vec<_>>(), ordinary.keys().collect::<Vec<_>>());
        assert_eq!(folders_have_no_size(fast), folders_have_no_size(ordinary));
    }
}

#[test]
fn a_listing_longer_than_the_buffer_is_read_to_its_end() {
    let folder = Folder::new();
    for number in 0..6000 {
        folder.file(&format!("a-file-with-quite-a-long-name-to-fill-the-buffer-{number}.dat"), 1);
    }
    let tree = read(&folder.path);
    assert_eq!(tree.file_count(), 6000);
    assert_eq!(whole(&tree, Measure::Apparent), 6000);
}

#[test]
fn sizes_come_from_the_disk_and_links_count_once() {
    let folder = varied();
    let tree = read(&folder.path);
    let apparent = whole(&tree, Measure::Apparent);
    assert_eq!(apparent, 1200 + 9000 + 70_000 + 5000 + 40_000_000 + "notes.txt".len() as u64);
    assert!(whole(&tree, Measure::Disk) < 200_000, "a hollow file takes no room");
    let counted = !tree.node(find(&tree, "notes.txt")).counted_elsewhere();
    let again = tree.node(find(&tree, "source/again.txt")).counted_elsewhere();
    assert!(counted && again, "the name that sorts first has the size");
    assert!(tree.node(find(&tree, "shortcut")).is_symlink());
}

#[test]
fn every_scan_agrees_however_many_threads_there_are() {
    let folder = varied();
    let one = scan(&folder.path, &Privacy::open(), &Progress::default(), 1).expect("it reads");
    let many = scan(&folder.path, &Privacy::open(), &Progress::default(), 12).expect("it reads");
    assert_eq!(contents(&one), contents(&many));
}

#[test]
fn a_link_to_a_folder_above_is_not_followed() {
    let folder = varied();
    symlink(&folder.path, folder.path.join("source/around")).expect("links can be made");
    let tree = read(&folder.path);
    assert!(!tree.node(find(&tree, "source/around")).is_folder());
}

#[test]
fn a_folder_that_cannot_be_read_is_listed_and_the_rest_is_counted() {
    let folder = varied();
    let shut = folder.path.join("shut");
    folder.file("shut/secret.txt", 10);
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).expect("it's ours");
    let tree = read(&folder.path);
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).expect("it's ours");
    assert_eq!(tree.skipped, [(find(&tree, "shut"), Skipped::Denied)]);
    assert!(whole(&tree, Measure::Disk) > 0);
}

#[test]
fn a_missing_folder_or_a_file_says_so() {
    let folder = varied();
    let result = |path: &Path| scan(path, &Privacy::open(), &Progress::default(), 2).map(|_| ());
    assert_eq!(result(&folder.path.join("nowhere")), Err(Stopped::Unreadable(std::io::ErrorKind::NotFound)));
    assert_eq!(result(&folder.path.join("notes.txt")), Err(Stopped::Unreadable(std::io::ErrorKind::NotADirectory)));
}

#[test]
fn a_cancelled_scan_stops() {
    let folder = varied();
    let progress = Progress::default();
    progress.cancel();
    assert_eq!(scan(&folder.path, &Privacy::open(), &progress, 4).map(|_| ()), Err(Stopped::Cancelled));
}

#[test]
fn private_folders_are_left_out_unless_picked() {
    let home = Folder::named("someone");
    home.file("Documents/letter.txt", 5000);
    home.file("Library/Containers/app/data", 5000);
    home.file("Code/main.rs", 5000);
    let privacy = Privacy::guarding(&home.path);
    let scanned =
        |path: &Path| scan(path, &privacy.clone().for_scan_of(path), &Progress::default(), 2).expect("it reads");
    let tree = scanned(&home.path);
    let mut left_out: Vec<String> = tree.skipped.iter().map(|(node, _)| tree.path_from_root(*node)).collect();
    left_out.sort();
    assert_eq!(left_out, ["Documents", "Library/Containers"]);
    assert!(tree.skipped.iter().all(|(_, why)| *why == Skipped::Private));
    assert_eq!(tree.file_count(), 1);
    assert_eq!(scanned(&home.path.join("Documents")).file_count(), 1, "picking one is asking for it");
}

#[test]
fn rescanning_one_folder_gives_what_reading_everything_would() {
    let folder = varied();
    let before = read(&folder.path);
    // The folder's own date doesn't change when a file in it grows.
    folder.file("source/deep/er/library.rs", 300_000);
    folder.file("source/deep/new.kind", 40_000);
    fs::remove_file(folder.path.join("source/main.rs")).expect("it's ours");
    let source = find(&before, "source");
    let after = before.with_folder(source, &read(&folder.path.join("source")));
    assert_eq!(contents(&after), contents(&read(&folder.path)));
    assert_ne!(contents(&after), contents(&before));
    for (place, about) in after.folders.iter().enumerate().skip(1) {
        assert!(after.node(about.node).parent < place as u32, "folders come after the ones they're in");
    }
}

#[test]
fn rescanning_moves_a_shared_size_when_its_first_name_goes() {
    let folder = varied();
    folder.file("aaa/first", 0);
    fs::hard_link(folder.path.join("notes.txt"), folder.path.join("aaa/notes")).expect("links can be made");
    let before = read(&folder.path);
    assert!(before.node(find(&before, "notes.txt")).counted_elsewhere());
    fs::remove_file(folder.path.join("aaa/notes")).expect("it's ours");
    let after = before.with_folder(find(&before, "aaa"), &read(&folder.path.join("aaa")));
    assert!(!after.node(find(&after, "notes.txt")).counted_elsewhere());
    assert_eq!(whole(&after, Measure::Disk), whole(&read(&folder.path), Measure::Disk));
}

#[test]
fn rescanning_forgets_old_trouble_in_the_folder() {
    let folder = varied();
    let mut before = read(&folder.path);
    let (source, deep) = (find(&before, "source"), find(&before, "source/deep"));
    before.skipped = vec![(source, Skipped::Failed), (deep, Skipped::Denied), (ROOT, Skipped::Failed)];
    let after = before.with_folder(source, &read(&folder.path.join("source")));
    assert_eq!(after.skipped, [(ROOT, Skipped::Failed)]);
}

#[test]
fn reading_changes_nothing() {
    let folder = varied();
    let first = read(&folder.path);
    read(&folder.path);
    assert_eq!(contents(&first), contents(&read(&folder.path)));
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "looks at this machine's own top folder, without going into anything"]
fn the_data_volume_counts_as_a_mount() {
    let mut mounts = Vec::new();
    let mut note = |entry: Entry| mounts.extend(entry.mount.then(|| entry.name.to_owned()));
    macos::Lister::default().list(Path::new("/System/Volumes"), &mut note).expect("it lists");
    assert!(mounts.iter().any(|name| name == "Data"), "{mounts:?}");
}
