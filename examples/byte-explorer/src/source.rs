#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
use std::io;
#[cfg(unix)]
use std::os::unix::fs::FileExt;
#[cfg(windows)]
use std::os::windows::fs::FileExt;
use std::sync::Arc;

#[derive(Clone)]
enum Bytes {
    Held(Arc<[u8]>),
    #[cfg(not(target_arch = "wasm32"))]
    Disk(Arc<File>),
}

/// The bytes of a file as they were opened, read a part at a time.
#[derive(Clone)]
pub struct Source {
    bytes: Bytes,
    length: u64,
}

impl Source {
    pub fn held(bytes: impl Into<Arc<[u8]>>) -> Source {
        let bytes = bytes.into();
        Source { length: bytes.len() as u64, bytes: Bytes::Held(bytes) }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn disk(file: File) -> io::Result<Source> {
        let length = file.metadata()?.len();
        Ok(Source { bytes: Bytes::Disk(Arc::new(file)), length })
    }

    pub fn length(&self) -> u64 {
        self.length
    }

    /// Fills as much of `into` as there is, and says how much that was.
    pub fn read(&self, start: u64, into: &mut [u8]) -> io::Result<usize> {
        let wanted = self.length.saturating_sub(start).min(into.len() as u64) as usize;
        let into = &mut into[..wanted];
        match &self.bytes {
            Bytes::Held(bytes) => {
                if wanted > 0 {
                    let start = start as usize;
                    into.copy_from_slice(&bytes[start..start + wanted]);
                }
                Ok(wanted)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Bytes::Disk(file) => read_from(file, start, into),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_from(file: &File, start: u64, into: &mut [u8]) -> io::Result<usize> {
    let mut done = 0;
    while done < into.len() {
        match read_part(file, &mut into[done..], start + done as u64) {
            Ok(0) => break,
            Ok(count) => done += count,
            Err(problem) if problem.kind() == io::ErrorKind::Interrupted => {}
            Err(problem) => return Err(problem),
        }
    }
    Ok(done)
}

#[cfg(unix)]
fn read_part(file: &File, into: &mut [u8], start: u64) -> io::Result<usize> {
    file.read_at(into, start)
}

#[cfg(windows)]
fn read_part(file: &File, into: &mut [u8], start: u64) -> io::Result<usize> {
    file.seek_read(into, start)
}

#[cfg(test)]
mod tests;
