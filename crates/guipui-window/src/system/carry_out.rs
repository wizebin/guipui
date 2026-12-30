//! Dragging files from a window to another application.

use guipui::file::File;
#[cfg(any(target_os = "macos", windows))]
pub use system::carry_out;
use winit::window::Window;

#[cfg(not(any(target_os = "macos", windows)))]
pub fn carry_out(_window: &dyn Window, _files: Vec<File>) {}

#[cfg(target_os = "macos")]
mod macos;

#[cfg(any(target_os = "macos", windows))]
mod system {
    use std::fs;
    use std::hash::{BuildHasher, RandomState};
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    #[cfg(windows)]
    use drag::{DragItem, Image, Options, start_drag};
    use guipui::geometry::{Point, Rect};
    use guipui::paint::Color;
    use guipui::paint::canvas::Canvas;

    #[cfg(target_os = "macos")]
    use super::macos::carry;
    use super::{File, Window};

    const NAMED: &str = "guipui-drag-";
    const KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);

    static DRAGS: AtomicU32 = AtomicU32::new(0);

    /// Whatever a file was dropped on may read it long after the drag, so what's left behind goes later on.
    fn tidy(temporary: &Path) {
        let old = |entry: &fs::DirEntry| {
            let changed = entry.metadata().and_then(|about| about.modified()).ok();
            entry.file_name().to_string_lossy().starts_with(NAMED)
                && changed.and_then(|changed| changed.elapsed().ok()).is_some_and(|age| age > KEPT_FOR)
        };
        for entry in fs::read_dir(temporary).into_iter().flatten().flatten().filter(old) {
            fs::remove_dir_all(entry.path()).ok();
        }
    }

    fn private_folder(path: &Path) -> io::Result<()> {
        #[cfg(unix)]
        return std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(path);
        #[cfg(not(unix))]
        fs::create_dir(path)
    }

    /// A file with no place of its own needs one for another application to find it at.
    fn placed(folder: &Path, file: &File) -> Option<PathBuf> {
        if let Some(path) = file.path() {
            return path.canonicalize().ok();
        }
        if !folder.exists() {
            private_folder(folder).ok()?;
        }
        let name = Path::new(file.name());
        let ending = name.extension().map(|ending| format!(".{}", ending.to_string_lossy())).unwrap_or_default();
        let stem = name.file_stem()?.to_string_lossy();
        // Several can have the same name.
        let numbered = (2..).map(|number| folder.join(format!("{stem} {number}{ending}")));
        for path in std::iter::once(folder.join(name.file_name()?)).chain(numbered) {
            match fs::File::create_new(&path) {
                Err(why) if why.kind() == io::ErrorKind::AlreadyExists => {}
                made => {
                    return match made.and_then(|mut made| made.write_all(&file.read()?)) {
                        Ok(()) => Some(path),
                        Err(why) => {
                            log::error!("{:?} can't be dragged out: {why}", file.name());
                            None
                        }
                    };
                }
            }
        }
        None
    }

    fn sheet() -> Vec<u8> {
        let canvas = Canvas::new(40, 48);
        canvas.draw(|painter| {
            painter.rect(Rect::new(2.0, 2.0, 36.0, 44.0), 5.0, Color::srgb(0.55, 0.58, 0.64));
            painter.rect(Rect::new(3.0, 3.0, 34.0, 42.0), 4.0, Color::WHITE);
            for line in 0..4 {
                let top = 13.0 + line as f32 * 7.0;
                painter.line(Point::new(10.0, top), Point::new(30.0, top), 2.0, Color::srgb(0.7, 0.73, 0.78));
            }
        });
        canvas.shown(40, 48, 1.0).encode_png().unwrap_or_default()
    }

    #[cfg(windows)]
    fn carry(window: &dyn Window, paths: Vec<PathBuf>, picture: Vec<u8>) -> Result<(), drag::Error> {
        start_drag(&window, DragItem::Files(paths), Image::Raw(picture), |_, _| {}, Options::default())
    }

    pub fn carry_out(window: &dyn Window, files: Vec<File>) {
        let drag = DRAGS.fetch_add(1, Ordering::Relaxed);
        let temporary = std::env::temp_dir();
        if drag == 0 {
            tidy(&temporary);
        }
        let folder = temporary.join(format!("{NAMED}{:016x}", RandomState::new().hash_one(drag)));
        let paths: Vec<PathBuf> = files.iter().filter_map(|file| placed(&folder, file)).collect();
        if paths.is_empty() {
            return;
        }
        if let Err(problem) = carry(window, paths, sheet()) {
            log::error!("files can't be dragged from this window: {problem}");
        }
    }
    #[cfg(test)]
    mod tests {
        use std::fs;

        use guipui::file::File;

        use super::placed;

        #[test]
        fn files_with_one_name_between_them_are_all_carried() {
            let folder = std::env::temp_dir().join(format!("guipui-carried-{}", std::process::id()));
            let files = [File::held("home.svg", *b"one"), File::held("home.svg", *b"two"), File::held("bare", *b"3")];
            let paths = files.iter().map(|file| placed(&folder, file).expect("it's written")).collect::<Vec<_>>();
            let found = paths.iter().map(|path| fs::read(path).expect("it's there")).collect::<Vec<_>>();
            fs::remove_dir_all(&folder).ok();
            assert_eq!(found, [b"one".to_vec(), b"two".to_vec(), b"3".to_vec()]);
            assert!(paths[1].ends_with("home 2.svg"));
        }
    }
}
