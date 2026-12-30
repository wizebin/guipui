//! Files being dragged over a window from another application.

#[cfg(target_arch = "wasm32")]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_arch = "wasm32")]
use guipui::file::File;
#[cfg(target_arch = "wasm32")]
use guipui::geometry::Point;
#[cfg(not(target_arch = "wasm32"))]
pub use paths::path_of;

#[cfg(target_arch = "wasm32")]
pub static TAKES: AtomicBool = AtomicBool::new(true);

#[cfg(target_arch = "wasm32")]
pub fn takes() -> bool {
    TAKES.load(Ordering::Relaxed)
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Debug)]
pub enum Carried {
    Over { position: Point },
    Left,
    Dropped(Vec<File>),
}

#[cfg(not(target_arch = "wasm32"))]
mod paths {
    #[cfg(unix)]
    use std::ffi::OsString;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStringExt;
    use std::path::PathBuf;

    fn hex(digit: u8) -> Option<u8> {
        char::from(digit).to_digit(16).map(|value| value as u8)
    }

    fn decoded(text: &str) -> Vec<u8> {
        let bytes = text.as_bytes();
        let mut made = Vec::with_capacity(bytes.len());
        let mut at = 0;
        while at < bytes.len() {
            let pair = bytes.get(at + 1).copied().and_then(hex).zip(bytes.get(at + 2).copied().and_then(hex));
            match (bytes[at], pair) {
                (b'%', Some((high, low))) => {
                    made.push(high * 16 + low);
                    at += 3;
                }
                (plain, _) => {
                    made.push(plain);
                    at += 1;
                }
            }
        }
        made
    }

    #[cfg(unix)]
    fn native(_computer: &str, path: &str) -> PathBuf {
        PathBuf::from(OsString::from_vec(decoded(path)))
    }

    #[cfg(not(unix))]
    fn native(computer: &str, path: &str) -> PathBuf {
        let path = String::from_utf8_lossy(&decoded(path)).replace('/', "\\");
        if computer.is_empty() || computer == "localhost" {
            // `/C:/notes`, where the first isn't part of it.
            PathBuf::from(path.trim_start_matches('\\'))
        } else {
            PathBuf::from(format!("\\\\{computer}{path}"))
        }
    }

    /// The file that a `file://` address is of.
    pub fn path_of(address: &str) -> Option<PathBuf> {
        let rest = address.trim_end().strip_prefix("file://")?;
        let (computer, path) = rest.split_at(rest.find('/')?);
        Some(native(computer, path))
    }

    #[cfg(all(test, unix))]
    mod tests {
        use std::path::PathBuf;

        use super::path_of;

        #[test]
        fn a_file_is_found_by_its_address() {
            assert_eq!(path_of("file:///tmp/two%20words.txt\r"), Some(PathBuf::from("/tmp/two words.txt")));
            assert_eq!(path_of("file://desk/tmp/100%"), Some(PathBuf::from("/tmp/100%")));
            assert_eq!(path_of("https://example.com/one"), None);
        }
    }
}
