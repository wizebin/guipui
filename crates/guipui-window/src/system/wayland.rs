//! Copying, pasting and dropped files on Wayland, which winit leaves out. They need the window's own connection, because
//! the system answers only the client whose window is in front.

use std::ffi::{OsString, c_void};
use std::fs::File as OpenFile;
use std::io::{PipeReader, PipeWriter, Read, Write, pipe};
use std::os::fd::OwnedFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{JoinHandle, spawn};
use std::time::{Duration, Instant};

use guipui::file::File;
use guipui::geometry::Point;
use guipui::platform::Platform;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use smithay_client_toolkit::data_device_manager::data_device::{DataDevice, DataDeviceHandler};
use smithay_client_toolkit::data_device_manager::data_offer::{DataOfferHandler, DragOffer};
use smithay_client_toolkit::data_device_manager::data_source::{CopyPasteSource, DataSourceHandler};
use smithay_client_toolkit::data_device_manager::{DataDeviceManagerState, ReadPipe, WritePipe};
use smithay_client_toolkit::delegate_data_device;
use smithay_client_toolkit::reexports::client::backend::Backend;
use smithay_client_toolkit::reexports::client::globals::{GlobalListContents, registry_queue_init};
use smithay_client_toolkit::reexports::client::protocol::wl_data_device::WlDataDevice;
use smithay_client_toolkit::reexports::client::protocol::wl_data_device_manager::DndAction;
use smithay_client_toolkit::reexports::client::protocol::wl_data_source::WlDataSource;
use smithay_client_toolkit::reexports::client::protocol::wl_keyboard::{self, WlKeyboard};
use smithay_client_toolkit::reexports::client::protocol::wl_pointer::{self, WlPointer};
use smithay_client_toolkit::reexports::client::protocol::wl_registry::{self, WlRegistry};
use smithay_client_toolkit::reexports::client::protocol::wl_seat::{self, Capability, WlSeat};
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};

use crate::system::carry::{Carried, takes};

const FILES: &str = "text/uri-list";
const COPIED: &str = "x-special/gnome-copied-files";
const TEXT: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
/// How long an application that has stopped answering can hold a paste up.
const PATIENCE: Timespec = Timespec { tv_sec: 1, tv_nsec: 0 };
/// Everything waits while another application hands something over, and it may never end.
const LONGEST: Duration = Duration::from_secs(10);
const MOST_BYTES: usize = 1 << 28;

type OnCarry = Arc<dyn Fn(Carried) + Send + Sync>;

struct Seat {
    seat: WlSeat,
    device: DataDevice,
    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
}

#[derive(Default)]
struct Shared {
    seats: Vec<Seat>,
    /// The latest press or change of focus, which copying has to name.
    latest: Option<(WlSeat, u32)>,
    source: Option<CopyPasteSource>,
    copied: Vec<(String, Arc<[u8]>)>,
}

struct State {
    shared: Arc<Mutex<Shared>>,
    on_carry: OnCarry,
    carrying: Option<(usize, bool)>,
    dropping: Option<JoinHandle<()>>,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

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

fn paths(list: &[u8]) -> Vec<PathBuf> {
    let list = String::from_utf8_lossy(list);
    let files = list.lines().filter_map(|line| line.trim_end().strip_prefix("file://"));
    let after_computer = files.filter_map(|rest| rest.find('/').map(|start| &rest[start..]));
    after_computer.map(|path| PathBuf::from(OsString::from_vec(decoded(path)))).collect()
}

pub fn address_of(file: &Path) -> String {
    let mut address = "file://".to_owned();
    for byte in file.as_os_str().as_bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'.' | b'-' | b'_' | b'~' => address.push(*byte as char),
            other => address.push_str(&format!("%{other:02X}")),
        }
    }
    address
}

fn uri_list(files: &[PathBuf]) -> String {
    files.iter().map(|file| format!("{}\r\n", address_of(file))).collect()
}

fn read_all(pipe: ReadPipe) -> Option<Vec<u8>> {
    let mut file = OpenFile::from(OwnedFd::from(pipe));
    let mut read = Vec::new();
    let mut chunk = [0; 16 * 1024];
    let started = Instant::now();
    while read.len() <= MOST_BYTES && started.elapsed() < LONGEST {
        match poll(&mut [PollFd::new(&file, PollFlags::IN)], Some(&PATIENCE)) {
            Ok(0) => return None,
            Err(Errno::INTR) => continue,
            Err(_) => return None,
            Ok(_) => {}
        }
        match file.read(&mut chunk).ok()? {
            0 => return Some(read),
            count => read.extend_from_slice(&chunk[..count]),
        }
    }
    None
}

fn accept(offer: &DragOffer, wanted: bool) {
    offer.accept_mime_type(offer.serial, wanted.then(|| FILES.to_owned()));
    let action = if wanted { DndAction::Copy } else { DndAction::None };
    offer.set_actions(action, action);
}

impl State {
    fn finish_dropping(&mut self) {
        if let Some(dropping) = self.dropping.take() {
            dropping.join().ok();
        }
    }

    fn latest(&self, seat: &WlSeat, serial: u32) {
        lock(&self.shared).latest = Some((seat.clone(), serial));
    }

    fn drag(&self, device: &WlDataDevice) -> Option<DragOffer> {
        let shared = lock(&self.shared);
        let seat = shared.seats.iter().find(|seat| seat.device.inner() == device)?;
        seat.device.data().drag_offer()
    }
}

impl DataDeviceHandler for State {
    fn enter(
        &mut self,
        _connection: &Connection,
        _queue: &QueueHandle<State>,
        device: &WlDataDevice,
        x: f64,
        y: f64,
        surface: &WlSurface,
    ) {
        let Some(offer) = self.drag(device) else { return };
        let has_files = offer.with_mime_types(|kinds| kinds.iter().any(|kind| kind == FILES));
        // Until the window has said, which it does for each move.
        accept(&offer, has_files);
        let surface = surface.id().as_ptr() as usize;
        self.carrying = has_files.then_some((surface, true));
        if has_files {
            (self.on_carry)(Carried::Over { surface, position: Point::new(x as f32, y as f32) });
        }
    }

    fn leave(&mut self, _connection: &Connection, _queue: &QueueHandle<State>, _device: &WlDataDevice) {
        if self.carrying.take().is_some() {
            (self.on_carry)(Carried::Left);
        }
    }

    fn motion(&mut self, _connection: &Connection, _queue: &QueueHandle<State>, device: &WlDataDevice, x: f64, y: f64) {
        let Some((surface, accepted)) = self.carrying else { return };
        (self.on_carry)(Carried::Over { surface, position: Point::new(x as f32, y as f32) });
        if let Some(offer) = self.drag(device).filter(|_| accepted != takes()) {
            accept(&offer, !accepted);
            self.carrying = Some((surface, !accepted));
        }
    }

    fn selection(&mut self, _connection: &Connection, _queue: &QueueHandle<State>, _device: &WlDataDevice) {}

    fn drop_performed(&mut self, connection: &Connection, _queue: &QueueHandle<State>, device: &WlDataDevice) {
        let Some(offer) = self.drag(device).filter(|_| self.carrying.take().is_some()) else { return };
        let on_carry = self.on_carry.clone();
        // Finishing a drop that nothing was accepted from is an error that closes the application.
        if offer.selected_action.is_empty() {
            on_carry(Carried::Left);
            return;
        }
        let Ok(pipe) = offer.receive(FILES.to_owned()) else { return on_carry(Carried::Left) };
        connection.flush().ok();
        let connection = connection.clone();
        self.finish_dropping();
        self.dropping = Some(spawn(move || {
            let dropped = read_all(pipe).map(|list| paths(&list)).unwrap_or_default();
            offer.finish();
            connection.flush().ok();
            let files: Vec<_> = dropped.into_iter().map(File::at).collect();
            on_carry(if files.is_empty() { Carried::Left } else { Carried::Dropped(files) });
        }));
    }
}

impl DataOfferHandler for State {
    fn source_actions(
        &mut self,
        _connection: &Connection,
        _queue: &QueueHandle<State>,
        _offer: &mut DragOffer,
        _actions: DndAction,
    ) {
    }

    fn selected_action(
        &mut self,
        _connection: &Connection,
        _queue: &QueueHandle<State>,
        _offer: &mut DragOffer,
        _actions: DndAction,
    ) {
    }
}

impl DataSourceHandler for State {
    fn accept_mime(
        &mut self,
        _connection: &Connection,
        _queue: &QueueHandle<State>,
        _source: &WlDataSource,
        _kind: Option<String>,
    ) {
    }

    fn send_request(
        &mut self,
        _connection: &Connection,
        _queue: &QueueHandle<State>,
        _source: &WlDataSource,
        kind: String,
        pipe: WritePipe,
    ) {
        let shared = lock(&self.shared);
        let Some((_, bytes)) = shared.copied.iter().find(|(name, _)| *name == kind) else { return };
        let bytes = bytes.clone();
        // Whoever is pasting may read slowly, or be this application.
        spawn(move || OpenFile::from(OwnedFd::from(pipe)).write_all(&bytes));
    }

    fn cancelled(&mut self, _connection: &Connection, _queue: &QueueHandle<State>, source: &WlDataSource) {
        let mut shared = lock(&self.shared);
        if shared.source.as_ref().is_some_and(|held| held.inner() == source) {
            shared.source = None;
            shared.copied.clear();
        }
    }

    fn dnd_dropped(&mut self, _connection: &Connection, _queue: &QueueHandle<State>, _source: &WlDataSource) {}

    fn dnd_finished(&mut self, _connection: &Connection, _queue: &QueueHandle<State>, _source: &WlDataSource) {}

    fn action(
        &mut self,
        _connection: &Connection,
        _queue: &QueueHandle<State>,
        _source: &WlDataSource,
        _action: DndAction,
    ) {
    }
}

delegate_data_device!(State);

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _state: &mut State,
        _registry: &WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _connection: &Connection,
        _queue: &QueueHandle<State>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        state: &mut State,
        seat: &WlSeat,
        event: wl_seat::Event,
        _data: &(),
        _connection: &Connection,
        queue: &QueueHandle<State>,
    ) {
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(has) } = event else { return };
        let mut shared = lock(&state.shared);
        let Some(known) = shared.seats.iter_mut().find(|known| known.seat == *seat) else { return };
        if !has.contains(Capability::Keyboard) {
            known.keyboard.take().iter().filter(|gone| gone.version() >= 3).for_each(WlKeyboard::release);
        } else if known.keyboard.is_none() {
            known.keyboard = Some(seat.get_keyboard(queue, seat.clone()));
        }
        if !has.contains(Capability::Pointer) {
            known.pointer.take().iter().filter(|gone| gone.version() >= 3).for_each(WlPointer::release);
        } else if known.pointer.is_none() {
            known.pointer = Some(seat.get_pointer(queue, seat.clone()));
        }
    }
}

impl Dispatch<WlKeyboard, WlSeat> for State {
    fn event(
        state: &mut State,
        _keyboard: &WlKeyboard,
        event: wl_keyboard::Event,
        seat: &WlSeat,
        _connection: &Connection,
        _queue: &QueueHandle<State>,
    ) {
        if let wl_keyboard::Event::Enter { serial, .. } | wl_keyboard::Event::Key { serial, .. } = event {
            state.latest(seat, serial);
        }
    }
}

impl Dispatch<WlPointer, WlSeat> for State {
    fn event(
        state: &mut State,
        _pointer: &WlPointer,
        event: wl_pointer::Event,
        seat: &WlSeat,
        _connection: &Connection,
        _queue: &QueueHandle<State>,
    ) {
        if let wl_pointer::Event::Button { serial, .. } = event {
            state.latest(seat, serial);
        }
    }
}

struct Clipboard {
    connection: Connection,
    queue: QueueHandle<State>,
    manager: DataDeviceManagerState,
    shared: Arc<Mutex<Shared>>,
}

impl Clipboard {
    fn read(&self, kinds: &[&str]) -> Option<Vec<u8>> {
        // The lock is let go of before reading, because the thread needs it when pasting what was copied here.
        let pipe = {
            let shared = lock(&self.shared);
            let offer = shared.seats.iter().find_map(|seat| seat.device.data().selection_offer())?;
            let kind = kinds.iter().find(|kind| offer.with_mime_types(|all| all.iter().any(|name| name == *kind)))?;
            offer.receive((*kind).to_owned()).ok()?
        };
        self.connection.flush().ok()?;
        read_all(pipe)
    }
}

impl Platform for Clipboard {
    fn read_clipboard(&mut self) -> Option<String> {
        self.read(&TEXT).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    fn write_clipboard(&mut self, text: &str) {
        self.write_kinds(text, &[]);
    }

    fn read_files(&mut self) -> Vec<PathBuf> {
        self.read(&[FILES]).map(|list| paths(&list)).unwrap_or_default()
    }

    fn write_files(&mut self, files: &[PathBuf]) -> bool {
        let list = uri_list(files);
        let names: Vec<String> = files.iter().map(|path| path.display().to_string()).collect();
        // GNOME's file manager takes no other.
        let known = format!("copy\n{}", list.trim_end().replace("\r\n", "\n"));
        self.write_kinds(&names.join("\n"), &[(FILES, list.as_bytes()), (COPIED, known.as_bytes())]);
        true
    }

    fn read_kind(&mut self, kind: &str) -> Option<Vec<u8>> {
        self.read(&[kind])
    }

    fn write_kinds(&mut self, text: &str, kinds: &[(&str, &[u8])]) {
        let words: Arc<[u8]> = text.as_bytes().into();
        let rich = kinds.iter().map(|(kind, bytes)| ((*kind).to_owned(), Arc::from(*bytes)));
        let copied: Vec<_> = rich.chain(TEXT.map(|kind| (kind.to_owned(), words.clone()))).collect();
        let mut shared = lock(&self.shared);
        let Some((seat, serial)) = shared.latest.clone() else { return };
        let source = self.manager.create_copy_paste_source(&self.queue, copied.iter().map(|(kind, _)| kind));
        let Some(found) = shared.seats.iter().find(|known| known.seat == seat) else { return };
        source.set_selection(&found.device, serial);
        shared.copied = copied;
        shared.source = Some(source);
        self.connection.flush().ok();
    }
}

/// Listens on a thread of its own until dropped, which has to be before the window's connection closes.
pub struct Wayland {
    stop: Option<PipeWriter>,
    thread: Option<JoinHandle<()>>,
}

fn listen(connection: &Connection, mut events: EventQueue<State>, state: &mut State, stopped: &PipeReader) {
    while events.dispatch_pending(state).is_ok() && connection.flush().is_ok() {
        let Some(reading) = events.prepare_read() else { continue };
        let (fresh, stopping) = {
            let from_system = reading.connection_fd();
            let mut waiting = [PollFd::new(&from_system, PollFlags::IN), PollFd::new(stopped, PollFlags::IN)];
            match poll(&mut waiting, None) {
                Ok(_) => (!waiting[0].revents().is_empty(), !waiting[1].revents().is_empty()),
                Err(Errno::INTR) => (false, false),
                Err(_) => return,
            }
        };
        if stopping {
            return;
        }
        if fresh {
            // A real failure shows up again when dispatching.
            reading.read().ok();
        }
    }
}

impl Wayland {
    /// # Safety
    ///
    /// `display` has to be a `wl_display` that outlives what this gives back.
    pub unsafe fn listen(display: *mut c_void, on_carry: OnCarry) -> Option<(Wayland, Box<dyn Platform>)> {
        let connection = Connection::from_backend(unsafe { Backend::from_foreign_display(display.cast()) });
        let (globals, mut events) = registry_queue_init::<State>(&connection).ok()?;
        let queue = events.handle();
        let manager = DataDeviceManagerState::bind(&globals, &queue).ok()?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let found = globals.contents().clone_list().into_iter().filter(|global| global.interface == "wl_seat");
        for global in found {
            let seat: WlSeat = globals.registry().bind(global.name, global.version.min(5), &queue, ());
            let device = manager.get_data_device(&queue, &seat);
            lock(&shared).seats.push(Seat { seat, device, keyboard: None, pointer: None });
        }
        let mut state = State { shared: shared.clone(), on_carry, carrying: None, dropping: None };
        // Seats say what they have, so the first press is heard.
        events.roundtrip(&mut state).ok()?;
        let (stopped, stop) = pipe().ok()?;
        let listening = connection.clone();
        let thread = spawn(move || {
            listen(&listening, events, &mut state, &stopped);
            state.finish_dropping();
        });
        let clipboard = Clipboard { connection, queue, manager, shared };
        Some((Wayland { stop: Some(stop), thread: Some(thread) }, Box::new(clipboard)))
    }
}

impl Drop for Wayland {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{paths, uri_list};

    #[test]
    fn lists_of_files_are_read_whoever_wrote_them() {
        let list =
            "# copied\r\nfile:///home/me/a%20b.svg\r\nfile://computer/tmp/caf%C3%A9.svg\r\nhttps://example.com/c\r\n";
        assert_eq!(paths(list.as_bytes()), [PathBuf::from("/home/me/a b.svg"), PathBuf::from("/tmp/café.svg")]);
        let odd = [PathBuf::from("/home/me/a b%20#\u{e9}.svg"), PathBuf::from("/tmp/plain")];
        assert_eq!(paths(uri_list(&odd).as_bytes()), odd);
        assert_eq!(paths(b"copy\nfile:///tmp/100%.svg"), [PathBuf::from("/tmp/100%.svg")]);
        assert!(paths(b"").is_empty());
    }
}
