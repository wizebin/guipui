//! Gives a link to the copy of an application that's already open, rather than opening another for it.

use std::io::{self, Read, Write};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

#[cfg(unix)]
use crate::handover::unix as system;
#[cfg(windows)]
use crate::handover::windows as system;

const PATIENCE: Duration = Duration::from_secs(2);
/// How often a copy that isn't the one that hears links looks whether that one has gone.
const LOOK_AGAIN: Duration = Duration::from_secs(5);
const LONGEST: usize = 64 * 1024;
const HEARD: &[u8] = b"ok\n";

/// False if no copy took it in time, and then it's for whoever asked.
pub fn hand_over(name: &str, address: &str) -> bool {
    let (name, address) = (name.to_owned(), address.to_owned());
    let (tell, told) = channel();
    thread::spawn(move || {
        let _ = tell.send(system::reach(&name).and_then(|open| give(open, &address)));
    });
    matches!(told.recv_timeout(PATIENCE), Ok(Ok(())))
}

pub fn listen(name: &str, hear: impl Fn(&str) + Send + 'static) {
    let name = name.to_owned();
    thread::spawn(move || {
        loop {
            // There may be nowhere to listen, and an application does without.
            let _ = system::take(&name, &|stream| serve(stream, &hear));
            thread::sleep(LOOK_AGAIN);
        }
    });
}

fn give(mut open: impl Read + Write, address: &str) -> io::Result<()> {
    open.write_all(format!("{}\n", address.replace('\n', "")).as_bytes())?;
    open.flush()?;
    let mut answer = [0; HEARD.len()];
    open.read_exact(&mut answer)?;
    if answer == HEARD { Ok(()) } else { Err(io::ErrorKind::InvalidData.into()) }
}

fn serve(stream: &mut (impl Read + Write), hear: &impl Fn(&str)) -> io::Result<()> {
    let mut said = Vec::new();
    let mut piece = [0; 512];
    while said.len() < LONGEST {
        let read = stream.read(&mut piece)?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        said.extend_from_slice(&piece[..read]);
        if let Some(address) = said.strip_suffix(b"\n") {
            hear(std::str::from_utf8(address).map_err(|_| io::ErrorKind::InvalidData)?);
            stream.write_all(HEARD)?;
            return stream.flush();
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

#[cfg(unix)]
mod unix {
    use std::fs::{self, File};
    use std::io;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::time::Duration;

    const PATIENCE: Duration = Duration::from_secs(1);

    /// Only the user can reach what's in here, and it's emptied as they log out.
    fn place(name: &str, ending: &str) -> io::Result<PathBuf> {
        let folder = std::env::var_os("XDG_RUNTIME_DIR").filter(|folder| !folder.is_empty());
        Ok(PathBuf::from(folder.ok_or(io::ErrorKind::NotFound)?).join(format!("guipui-{name}.{ending}")))
    }

    pub fn reach(name: &str) -> io::Result<UnixStream> {
        UnixStream::connect(place(name, "sock")?)
    }

    pub fn take(name: &str, serve: &dyn Fn(&mut UnixStream) -> io::Result<()>) -> io::Result<()> {
        // Held for as long as it listens, so a socket that's there without it was left behind.
        let held = File::create(place(name, "lock")?)?;
        held.try_lock()?;
        let socket = place(name, "sock")?;
        match fs::remove_file(&socket) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
            _ => {}
        }
        for stream in UnixListener::bind(&socket)?.incoming() {
            let mut stream = stream?;
            stream.set_read_timeout(Some(PATIENCE))?;
            stream.set_write_timeout(Some(PATIENCE))?;
            let _ = serve(&mut stream);
        }
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::{null, null_mut};
    use std::thread;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
        GetNamedPipeServerSessionId, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

    const ROOM: u32 = 4096;

    fn session() -> io::Result<u32> {
        let mut session = 0;
        // SAFETY: it writes one number to where it's told.
        let found = unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
        if found == 0 { Err(io::Error::last_os_error()) } else { Ok(session) }
    }

    fn place(name: &str) -> io::Result<String> {
        Ok(format!(r"\\.\pipe\guipui-{name}-{}", session()?))
    }

    pub fn reach(name: &str) -> io::Result<File> {
        let place = place(name)?;
        let open = loop {
            // Whoever is on the other end may know who this is, and can't act as them.
            match OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(&place) {
                Err(why) if why.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                    thread::sleep(Duration::from_millis(20));
                }
                opened => break opened?,
            }
        };
        let (mut server, mut process) = (0, 0);
        let pipe = open.as_raw_handle();
        // SAFETY: the pipe is open, and each writes one number to where it's told.
        let known = unsafe {
            GetNamedPipeServerSessionId(pipe, &mut server) != 0 && GetNamedPipeServerProcessId(pipe, &mut process) != 0
        };
        // Anyone on the computer can make a pipe by this name first.
        if !known || server != session()? {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // Only what the user has just started may let another come to the front. SAFETY: it takes a number.
        unsafe { AllowSetForegroundWindow(process) };
        Ok(open)
    }

    pub fn take(name: &str, serve: &dyn Fn(&mut File) -> io::Result<()>) -> io::Result<()> {
        let place: Vec<u16> = place(name)?.encode_utf16().chain([0]).collect();
        // SAFETY: the name ends with a zero. Without anything said of who may, only the user can write to it.
        let pipe = unsafe {
            CreateNamedPipeW(
                place.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                ROOM,
                ROOM,
                0,
                null(),
            )
        };
        if pipe == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: it was just made, and nothing else has it.
        let mut stream = File::from(unsafe { OwnedHandle::from_raw_handle(pipe) });
        loop {
            // SAFETY: the pipe is open for as long as `stream` is.
            let connected = unsafe { ConnectNamedPipe(pipe, null_mut()) } != 0;
            if !connected {
                let why = io::Error::last_os_error();
                if why.raw_os_error() != Some(ERROR_PIPE_CONNECTED as i32) {
                    return Err(why);
                }
            }
            let _ = serve(&mut stream);
            // SAFETY: as above. The answer is lost if it hasn't been read before the other end is let go.
            unsafe {
                FlushFileBuffers(pipe);
                DisconnectNamedPipe(pipe);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{LONGEST, hand_over, listen};

    #[test]
    fn a_link_reaches_the_copy_that_is_open_and_no_other() {
        if cfg!(unix) && std::env::var_os("XDG_RUNTIME_DIR").is_none() {
            return;
        }
        let name = format!("test{}", std::process::id());
        assert!(!hand_over(&name, "ourapp://nobody"), "no copy is open");
        let (tell, told) = channel();
        let second = tell.clone();
        listen(&name, move |address| tell.send(("first", address.to_owned())).unwrap());
        let began = Instant::now();
        while !hand_over(&name, "ourapp://people/Zo%C3%AB?side=2") {
            assert!(began.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(told.recv().unwrap(), ("first", "ourapp://people/Zo%C3%AB?side=2".to_owned()));
        listen(&name, move |address| second.send(("second", address.to_owned())).unwrap());
        thread::sleep(Duration::from_millis(100));
        for turn in 0..20 {
            assert!(hand_over(&name, &format!("ourapp://{turn}")));
            assert_eq!(told.recv().unwrap(), ("first", format!("ourapp://{turn}")));
        }
        assert!(!hand_over(&name, &"x".repeat(LONGEST + 1)), "one that never ends isn't heard");
        assert!(hand_over(&name, "ourapp://after"));
        assert_eq!(told.recv().unwrap().1, "ourapp://after");
    }
}
