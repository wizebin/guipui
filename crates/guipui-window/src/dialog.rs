use std::io;
use std::path::PathBuf;

use guipui::file::File;
#[cfg(target_arch = "wasm32")]
use js_sys::{Array, Uint8Array};
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
use rfd::{AsyncFileDialog, FileHandle};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast, JsValue};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_futures::spawn_local;
#[cfg(target_arch = "wasm32")]
use web_sys::{Blob, Event, HtmlAnchorElement, HtmlInputElement, Url};

use crate::Waker;
#[cfg(target_arch = "wasm32")]
use crate::web::{document, hear, read_files};
#[cfg(all(feature = "testing", not(target_arch = "wasm32")))]
use crate::{Asked, Wakes};

/// Ask from the main thread, and in a browser as something is pressed, or it may refuse. The answer comes later, on
/// another thread, so send it to wherever `Hooks::incoming` looks. The window is woken after.
#[derive(Clone, Debug, Default)]
pub struct Dialog {
    title: Option<String>,
    name: Option<String>,
    kinds: Vec<(String, Vec<String>)>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    starts_in: Option<PathBuf>,
}

impl Dialog {
    pub fn new() -> Dialog {
        Dialog::default()
    }

    pub fn title(self, title: impl Into<String>) -> Dialog {
        Dialog { title: Some(title.into()), ..self }
    }

    pub fn name(self, name: impl Into<String>) -> Dialog {
        Dialog { name: Some(name.into()), ..self }
    }

    /// The folder it shows first. A browser takes no notice.
    pub fn starts_in(self, folder: impl Into<PathBuf>) -> Dialog {
        Dialog { starts_in: Some(folder.into()), ..self }
    }

    pub fn kind(mut self, name: impl Into<String>, extensions: &[&str]) -> Dialog {
        self.kinds.push((name.into(), extensions.iter().map(|end| (*end).to_owned()).collect()));
        self
    }

    pub fn open(self, waker: &Waker, done: impl FnOnce(Option<File>) + Send + 'static) {
        self.pick(waker, false, |files| done(files.into_iter().next()));
    }

    pub fn open_many(self, waker: &Waker, done: impl FnOnce(Vec<File>) + Send + 'static) {
        self.pick(waker, true, done);
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Dialog {
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    fn made(self) -> AsyncFileDialog {
        let mut dialog = AsyncFileDialog::new();
        if let Some(title) = self.title {
            dialog = dialog.set_title(title);
        }
        if let Some(name) = self.name {
            dialog = dialog.set_file_name(name);
        }
        if let Some(folder) = self.starts_in {
            dialog = dialog.set_directory(folder);
        }
        self.kinds.iter().fold(dialog, |dialog, (name, ends)| dialog.add_filter(name, ends))
    }

    /// macOS makes it on this thread, and it's waited for on another so that the window stays alive.
    fn ask(self, waker: &Waker, wants: Wants, done: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
        #[cfg(feature = "testing")]
        if let Wakes::Bench(asked) = &waker.0 {
            let Dialog { title, name, .. } = self;
            asked.send(Asked::Dialog(DialogAsked { wants, title, name, done: Box::new(done) })).ok();
            return;
        }
        self.show(waker, wants, done);
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    fn show(self, waker: &Waker, wants: Wants, done: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
        let dialog = self.made();
        match wants {
            Wants::File => answer(waker, one(dialog.pick_file()), done),
            Wants::Folder => answer(waker, one(dialog.pick_folder()), done),
            Wants::Place => answer(waker, one(dialog.save_file()), done),
            Wants::Files => answer(waker, dialog.pick_files(), done),
        }
    }

    #[cfg(any(target_os = "ios", target_os = "android"))]
    fn show(self, waker: &Waker, wants: Wants, done: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
        log::warn!("a phone has no window to ask for {wants:?} in yet, so nothing was chosen");
        done(Vec::new());
        waker.wake();
    }

    fn pick(self, waker: &Waker, many: bool, done: impl FnOnce(Vec<File>) + Send + 'static) {
        let wants = if many { Wants::Files } else { Wants::File };
        self.ask(waker, wants, |paths| done(paths.iter().map(File::at).collect()));
    }

    /// Not in a browser, which shows no folders.
    pub fn open_folder(self, waker: &Waker, done: impl FnOnce(Option<PathBuf>) + Send + 'static) {
        self.ask(waker, Wants::Folder, |paths| done(paths.into_iter().next()));
    }

    /// Asks where to save and writes nothing, for what's written later or by something else. Not in a browser.
    pub fn save_place(self, waker: &Waker, done: impl FnOnce(Option<PathBuf>) + Send + 'static) {
        self.ask(waker, Wants::Place, |paths| done(paths.into_iter().next()));
    }

    pub fn save(self, waker: &Waker, contents: Vec<u8>, done: impl FnOnce(io::Result<Option<File>>) + Send + 'static) {
        self.ask(waker, Wants::Place, move |paths| {
            let place = paths.into_iter().next();
            done(place.map(|place| std::fs::write(&place, &contents).map(|()| File::at(&place))).transpose());
        });
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
fn answer<Chosen: IntoIterator<Item = FileHandle>>(
    waker: &Waker,
    asked: impl Future<Output = Option<Chosen>> + Send + 'static,
    done: impl FnOnce(Vec<PathBuf>) + Send + 'static,
) {
    let waker = waker.clone();
    std::thread::spawn(move || {
        let chosen = pollster::block_on(asked).into_iter().flatten();
        done(chosen.map(|handle| handle.path().to_owned()).collect());
        waker.wake();
    });
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
async fn one(asked: impl Future<Output = Option<FileHandle>>) -> Option<Vec<FileHandle>> {
    asked.await.map(|handle| vec![handle])
}

/// What a dialog is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
    File,
    Files,
    Folder,
    /// Where to save something.
    Place,
}

/// A dialog that was opened in a test, where none is shown. `Bench::choose` answers it.
#[cfg(all(feature = "testing", not(target_arch = "wasm32")))]
pub struct DialogAsked {
    pub wants: Wants,
    pub title: Option<String>,
    pub name: Option<String>,
    pub(crate) done: Box<dyn FnOnce(Vec<PathBuf>) + Send>,
}

#[cfg(target_arch = "wasm32")]
impl Dialog {
    fn pick(self, waker: &Waker, many: bool, done: impl FnOnce(Vec<File>) + 'static) {
        let make = || -> Option<HtmlInputElement> {
            let input: HtmlInputElement = document()?.create_element("input").ok()?.dyn_into().ok()?;
            input.set_type("file");
            input.set_multiple(many);
            let ends: Vec<String> = self.kinds.iter().flat_map(|(_, ends)| ends).map(|end| format!(".{end}")).collect();
            input.set_accept(&ends.join(","));
            input.set_attribute("style", "display: none").ok()?;
            document()?.body()?.append_child(&input).ok()?;
            Some(input)
        };
        let Some(input) = make() else { return done(Vec::new()) };
        let done = std::rc::Rc::new(std::cell::Cell::new(Some(done)));
        for name in ["change", "cancel"] {
            let (chosen, done, waker) = (input.clone(), done.clone(), waker.clone());
            hear(Some(input.clone()), name, false, move |_: Event| {
                let Some(done) = done.take() else { return };
                let (files, waker) = (read_files(chosen.files()), waker.clone());
                chosen.remove();
                spawn_local(async move {
                    done(files.await);
                    waker.wake();
                });
            });
        }
        input.click();
    }

    pub fn save(self, waker: &Waker, contents: Vec<u8>, done: impl FnOnce(io::Result<Option<File>>) + Send + 'static) {
        let name = self.name.unwrap_or_else(|| "file".to_owned());
        done(
            download(&name, &contents)
                .map(|()| Some(File::held(name, contents)))
                .map_err(|problem| io::Error::other(format!("{problem:?}"))),
        );
        waker.wake();
    }
}

#[cfg(target_arch = "wasm32")]
fn download(name: &str, contents: &[u8]) -> Result<(), JsValue> {
    let blob = Blob::new_with_u8_array_sequence(&Array::of1(&Uint8Array::from(contents)))?;
    let address = Url::create_object_url_with_blob(&blob)?;
    let document = document().ok_or("there's no page")?;
    let link: HtmlAnchorElement = document.create_element("a")?.dyn_into()?;
    link.set_href(&address);
    link.set_download(name);
    link.click();
    Url::revoke_object_url(&address)
}
