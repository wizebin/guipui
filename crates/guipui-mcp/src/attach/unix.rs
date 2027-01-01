use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Read, Write, stdin, stdout};
use std::net::Shutdown;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use super::{Running, file, parsed};
use crate::random;
use crate::wire::{Link, Shared};

const ENDING: &str = "sock";
const OWNER_ONLY: u32 = 0o700;

pub(crate) type Place = PathBuf;

/// Whoever owns a file this process has just made is who it runs as.
fn user() -> io::Result<u32> {
    let path = std::env::temp_dir().join(format!(".guipui-mcp-{:016x}", random()));
    let made = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
    let user = made.metadata().map(|about| about.uid());
    fs::remove_file(&path)?;
    user
}

fn folder() -> io::Result<PathBuf> {
    let user = user()?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|path| path.is_absolute());
    let path = runtime.unwrap_or_else(std::env::temp_dir).join(format!("guipui-mcp-{user}"));
    match DirBuilder::new().mode(OWNER_ONLY).create(&path) {
        Err(why) if why.kind() != ErrorKind::AlreadyExists => return Err(why),
        _ => {}
    }
    let about = fs::symlink_metadata(&path)?;
    if !about.is_dir() || about.uid() != user || about.mode() & 0o077 != 0 {
        return Err(io::Error::new(ErrorKind::PermissionDenied, format!("{} isn't private", path.display())));
    }
    Ok(path)
}

pub(crate) fn listen(name: &str) -> io::Result<(Place, UnixListener)> {
    let path = folder()?.join(file(name, std::process::id(), ENDING));
    // Left by an earlier process of the same number.
    if fs::symlink_metadata(&path).is_ok() {
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, Permissions::from_mode(0o600))?;
    Ok((path, listener))
}

pub(crate) fn accept(listener: &UnixListener, shared: &Arc<Shared>) -> io::Result<Arc<Link>> {
    let (stream, _) = listener.accept()?;
    let (writer, other) = (stream.try_clone()?, stream.try_clone()?);
    Ok(shared.serve(stream, writer, false, move || {
        // Not `Both`, which macOS refuses whole when the other side has already shut its half.
        other.shutdown(Shutdown::Write).ok();
        other.shutdown(Shutdown::Read).ok();
    }))
}

/// Connecting once more has the thread that listens look up and stop.
pub(crate) fn leave(place: &Path) {
    UnixStream::connect(place).ok();
    fs::remove_file(place).ok();
}

pub(crate) fn running() -> io::Result<Vec<Running>> {
    let folder = folder()?;
    let mut found = Vec::new();
    for entry in fs::read_dir(&folder)? {
        let path = entry?.path();
        let Some(running) = path.file_name().and_then(|name| parsed(name.to_str()?, ENDING)) else { continue };
        match UnixStream::connect(&path) {
            Ok(_) => found.push(running),
            Err(why) if why.kind() == ErrorKind::ConnectionRefused => fs::remove_file(&path)?,
            Err(_) => {}
        }
    }
    Ok(found)
}

/// Not `io::copy`, which on Linux has the kernel move it, and that waits for more before passing any on.
fn carry(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut held = [0; 8192];
    loop {
        match from.read(&mut held) {
            Ok(0) => return Ok(()),
            Ok(count) => {
                to.write_all(&held[..count])?;
                to.flush()?;
            }
            Err(why) if why.kind() == ErrorKind::Interrupted => {}
            Err(why) => return Err(why),
        }
    }
}

pub(crate) fn join(running: &Running) -> io::Result<()> {
    let stream = UnixStream::connect(folder()?.join(file(&running.name, running.process, ENDING)))?;
    let mut sending = stream.try_clone()?;
    thread::spawn(move || {
        carry(&mut stdin().lock(), &mut sending).ok();
        sending.shutdown(Shutdown::Write).ok();
    });
    carry(&mut &stream, &mut stdout().lock())
}
