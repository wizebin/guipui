//! What a second copy of an application was started with.

#[cfg(not(target_arch = "wasm32"))]
use std::env;
#[cfg(not(target_arch = "wasm32"))]
use std::ffi::OsStr;
use std::ffi::OsString;
#[cfg(unix)]
use std::os::unix::ffi::{OsStrExt, OsStringExt};
#[cfg(windows)]
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

/// How a second copy of an application was started, when `Window::only_copy` gives that to the one that's open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Started {
    /// What came after the program's name, as files to open do.
    pub arguments: Vec<OsString>,
    /// Where it was started. A path among the arguments may go on from here: `started.folder.join(argument)`.
    pub folder: PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl Started {
    pub(crate) fn now() -> Started {
        Started { arguments: env::args_os().skip(1).collect(), folder: env::current_dir().unwrap_or_default() }
    }

    /// Paths needn't be text, so each is written as numbers.
    pub(crate) fn written(&self) -> String {
        let all = std::iter::once(self.folder.as_os_str()).chain(self.arguments.iter().map(OsString::as_os_str));
        #[cfg(unix)]
        let units = |words: &OsStr| words.as_bytes().iter().map(|unit| format!("{unit:x}")).collect::<Vec<_>>();
        #[cfg(windows)]
        let units = |words: &OsStr| words.encode_wide().map(|unit| format!("{unit:x}")).collect::<Vec<_>>();
        all.map(|words| units(words).join(" ")).collect::<Vec<_>>().join(",")
    }

    pub(crate) fn read(written: &str) -> Option<Started> {
        let mut all = written.split(',').map(|words| {
            #[cfg(unix)]
            let units =
                words.split_whitespace().map(|unit| u8::from_str_radix(unit, 16).ok()).collect::<Option<Vec<_>>>();
            #[cfg(unix)]
            return units.map(OsString::from_vec);
            #[cfg(windows)]
            let units =
                words.split_whitespace().map(|unit| u16::from_str_radix(unit, 16).ok()).collect::<Option<Vec<_>>>();
            #[cfg(windows)]
            return units.map(|units| OsString::from_wide(&units));
        });
        let folder = PathBuf::from(all.next()??);
        Some(Started { arguments: all.collect::<Option<_>>()?, folder })
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStringExt;
    use std::path::PathBuf;

    use super::Started;

    #[test]
    fn what_it_was_started_with_is_read_as_it_was_written() {
        let odd = ["Zoë, and\nmore.txt", "", "--open"].map(OsString::from).to_vec();
        for arguments in [odd, vec![OsString::new()], Vec::new()] {
            let started = Started { arguments, folder: PathBuf::from("/some where") };
            assert_eq!(Started::read(&started.written()), Some(started));
        }
        assert_eq!(Started::read("nonsense"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_text_comes_through_whole() {
        let started = Started { arguments: vec![OsString::from_vec(vec![0xff, 0x2c, 0x0a])], ..Started::default() };
        assert_eq!(Started::read(&started.written()), Some(started));
    }
}
