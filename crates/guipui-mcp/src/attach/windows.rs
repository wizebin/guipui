use std::fs;
use std::io::{self, copy, stdin, stdout};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use interprocess::os::windows::named_pipe::pipe_mode::Bytes;
use interprocess::os::windows::named_pipe::{DuplexPipeStream, PipeListener, PipeListenerOptions};
use interprocess::os::windows::security_descriptor::SecurityDescriptor;

use widestring::U16CString;

use super::{Running, file, parsed};
use crate::random;
use crate::wire::{Link, Shared};

const ENDING: &str = "pipe";
const PIPE_BUSY: i32 = 231;
const OWNER_ONLY: &str = "D:P(A;;GA;;;OW)";

pub(crate) type Place = PathBuf;
type Listener = PipeListener<Bytes, Bytes>;

/// The user's own local folder, which others can't read. Each file in it holds the name of a pipe that can't be guessed.
fn folder() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("there's no LOCALAPPDATA"))?;
    let path = PathBuf::from(local).join("guipui-mcp");
    fs::create_dir_all(&path)?;
    Ok(path)
}

pub(crate) fn listen(name: &str) -> io::Result<(Place, Listener)> {
    let path = folder()?.join(file(name, std::process::id(), ENDING));
    let pipe = format!(r"\\.\pipe\guipui-mcp-{:016x}{:016x}", random(), random());
    let guard = SecurityDescriptor::deserialize(U16CString::from_str_truncate(OWNER_ONLY).as_ucstr())?;
    let listener =
        PipeListenerOptions::new().path(pipe.as_str()).security_descriptor(Some(guard)).create_duplex::<Bytes>()?;
    fs::write(&path, pipe)?;
    Ok((path, listener))
}

pub(crate) fn accept(listener: &Listener, shared: &Arc<Shared>) -> io::Result<Arc<Link>> {
    let (reader, writer) = listener.accept()?.split();
    Ok(shared.serve(reader, writer, false, || {}))
}

/// Connecting once more has the thread that listens look up and stop.
pub(crate) fn leave(place: &Path) {
    if let Ok(pipe) = fs::read_to_string(place) {
        DuplexPipeStream::<Bytes>::connect_by_path(pipe.as_str()).ok();
    }
    fs::remove_file(place).ok();
}

pub(crate) fn running() -> io::Result<Vec<Running>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder()?)? {
        let path = entry?.path();
        let Some(running) = path.file_name().and_then(|name| parsed(name.to_str()?, ENDING)) else { continue };
        match DuplexPipeStream::<Bytes>::connect_by_path(fs::read_to_string(&path)?.as_str()) {
            Ok(_) => found.push(running),
            Err(why) if why.raw_os_error() == Some(PIPE_BUSY) => found.push(running),
            Err(_) => fs::remove_file(&path)?,
        }
    }
    Ok(found)
}

pub(crate) fn join(running: &Running) -> io::Result<()> {
    let pipe = fs::read_to_string(folder()?.join(file(&running.name, running.process, ENDING)))?;
    let (mut reader, mut writer) = DuplexPipeStream::<Bytes>::connect_by_path(pipe.as_str())?.split();
    thread::spawn(move || {
        copy(&mut stdin().lock(), &mut writer).ok();
        // Closing the pipe is the only way to say that nothing more is coming.
        std::process::exit(0);
    });
    copy(&mut reader, &mut stdout().lock()).map(drop)
}
