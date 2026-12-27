use std::fs;
use std::sync::Arc;

use guipui::file::File;

use crate::format::{Project, decode, encode, load};
use crate::platform::save;
use crate::sample::bounce;
use crate::stage::Onion;
use crate::unfinished::Unfinished;

const CHECK_AT: usize = 12;
const CHECKED_FROM: usize = 16;

fn project() -> Project {
    let mut document = bounce();
    document.layer_mut(1).locked = true;
    document.layer_mut(1).opacity = 77;
    document.layer_mut(2).visible = false;
    document.layer_mut(2).name = "Línea 線".to_owned();
    document.transparent = true;
    let onion = Onion { on: false, before: 4, after: 0, strength: 9 };
    Project { document: Arc::new(document), onion, looping: false, frame: 3, layer: 1 }
}

fn resealed(mut file: Vec<u8>) -> Vec<u8> {
    if file.len() >= CHECKED_FROM {
        let check = crc32fast::hash(&file[CHECKED_FROM..]);
        file[CHECK_AT..CHECKED_FROM].copy_from_slice(&check.to_le_bytes());
    }
    file
}

fn with_length(mut file: Vec<u8>) -> Vec<u8> {
    let length = (file.len() - 24) as u64;
    file[16..24].copy_from_slice(&length.to_le_bytes());
    resealed(file)
}

#[test]
fn everything_comes_back_as_it_was() {
    let project = project();
    let file = encode(&project);
    let back = decode(&file).unwrap();
    let (mine, theirs) = (&project.document, &back.document);
    assert_eq!(
        (mine.size, mine.rate, mine.paper, mine.transparent),
        (theirs.size, theirs.rate, theirs.paper, theirs.transparent)
    );
    let holds = |project: &Project| project.document.frames.iter().map(|frame| frame.hold).collect::<Vec<_>>();
    assert_eq!(holds(&project), holds(&back));
    for (mine, theirs) in mine.layers.iter().zip(&theirs.layers) {
        assert_eq!(
            (&mine.name, mine.visible, mine.locked, mine.opacity),
            (&theirs.name, theirs.visible, theirs.locked, theirs.opacity)
        );
        assert!(mine.cells == theirs.cells, "{} changed", mine.name);
    }
    assert_eq!(
        (project.onion, project.looping, project.frame, project.layer),
        (back.onion, back.looping, back.frame, back.layer)
    );
    assert_eq!(encode(&back), file, "saving it again gives the same file");
    assert!(Arc::ptr_eq(theirs.cell(0, 0), theirs.cell(0, 9)), "drawings used twice are still kept once");
}

#[test]
fn files_are_small() {
    let project = project();
    let raw = 1280 * 720 * 4 * 30;
    assert!(encode(&project).len() < raw / 100);
}

#[test]
fn a_file_cut_short_anywhere_is_refused() {
    let file = encode(&project());
    for length in (0..200).chain((200..file.len()).step_by(997)).chain([file.len() - 1]) {
        assert!(decode(&file[..length]).is_err(), "{length} bytes");
        if length >= 24 {
            assert!(decode(&with_length(file[..length].to_vec())).is_err(), "{length} bytes, sealed");
        }
    }
    let longer = [file.clone(), vec![0]].concat();
    assert!(decode(&longer).is_err());
    assert!(decode(&with_length(longer)).is_err());
}

#[test]
fn a_changed_byte_is_noticed() {
    let file = encode(&project());
    for at in (0..120).chain((120..file.len()).step_by(1009)) {
        let mut changed = file.clone();
        changed[at] ^= 0x41;
        assert!(decode(&changed).is_err(), "byte {at}");
    }
}

#[test]
fn a_file_made_to_mislead_never_breaks_anything() {
    let file = encode(&project());
    let mut state = 0x1234_5678_u32;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    // The numbers saying how big everything is are at the start, and what refers to what is at the end.
    let ends: Vec<usize> = (16..80).chain(file.len() - 1600..file.len()).collect();
    for round in 0..600 {
        let mut changed = file.clone();
        for _ in 0..1 + round % 3 {
            let at = ends[random() as usize % ends.len()];
            changed[at] = [0, 1, 0x7f, 0xff, random() as u8][random() as usize % 5];
        }
        if let Ok(project) = decode(&resealed(changed)) {
            let document = &project.document;
            assert!(project.frame < document.frames.len() && project.layer < document.layers.len());
            assert!(document.layers.iter().all(|layer| layer.cells.len() == document.frames.len()));
        }
    }
}

#[test]
fn a_count_with_nothing_behind_it_is_refused() {
    let file = encode(&project());
    // The size, the current frame and layer, then how many tiles there are.
    for (at, bytes) in [(24, u32::MAX), (28, u32::MAX), (24, 0), (48, u32::MAX), (48, 5_000_000)] {
        let mut changed = file.clone();
        changed[at..at + 4].copy_from_slice(&bytes.to_le_bytes());
        assert!(decode(&resealed(changed)).is_err(), "{bytes} at {at}");
    }
}

#[test]
fn a_file_from_later_or_of_another_kind_says_so() {
    let mut file = encode(&project());
    file[8] = 2;
    assert!(decode(&file).unwrap_err().contains("newer"));
    assert!(decode(b"GIF89a and then some").unwrap_err().contains("isn't a flipbook"));
}

#[test]
fn saving_replaces_the_old_file_whole_or_not_at_all() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.flipbook");
    fs::write(&path, "old").unwrap();
    drop(Unfinished::new(&path).unwrap());
    assert_eq!(fs::read(&path).unwrap(), b"old");
    save(&project(), &path).unwrap();
    assert!(load(&File::at(path.as_path())).is_ok());
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1, "nothing else is left there");
    assert!(save(&project(), &folder.path().join("missing").join("a.flipbook")).is_err());
}
