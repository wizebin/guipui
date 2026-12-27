use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use guipui::access::Role;
use guipui::event::Response;
use guipui::geometry::{Point, Size};
use guipui::ui::Ui;
use guipui_window::app::Handle;

use crate::app::{App, Loaded, Msg};
use crate::privacy::Privacy;
use crate::scan::{Progress, scan};
use crate::tree::{NodeIndex, ROOT, Tree};
use crate::view::{refresh, view};

static NEXT: AtomicU32 = AtomicU32::new(0);

pub struct Folder {
    holder: PathBuf,
    pub path: PathBuf,
}

impl Folder {
    pub fn new() -> Folder {
        Folder::named("Projects")
    }

    pub fn named(name: &str) -> Folder {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let holder = std::env::temp_dir().join(format!("disk-space-test-{}-{number}", std::process::id()));
        let path = holder.join(name);
        fs::create_dir_all(&path).expect("a temporary folder can be made");
        Folder { path: path.canonicalize().expect("it was just made"), holder }
    }

    pub fn file(&self, inside: &str, bytes: usize) -> PathBuf {
        let path = self.place(inside);
        fs::write(&path, vec![7; bytes]).expect("files can be made");
        path
    }

    pub fn hollow(&self, inside: &str, bytes: u64) -> PathBuf {
        let path = self.place(inside);
        File::create(&path).and_then(|file| file.set_len(bytes)).expect("files can be made");
        path
    }

    fn place(&self, inside: &str) -> PathBuf {
        let path = self.path.join(inside);
        fs::create_dir_all(path.parent().expect("it's in the folder")).expect("folders can be made");
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.holder).ok();
    }
}

pub fn read(folder: &Path) -> Tree {
    scan(folder, &Privacy::open(), &Progress::default(), 4).expect("the folder can be read")
}

pub fn find(tree: &Tree, inside: &str) -> NodeIndex {
    let mut at = ROOT;
    for name in inside.split('/').filter(|name| !name.is_empty()) {
        let folder = tree.folder(at).unwrap_or_else(|| panic!("{name} isn't in a folder"));
        let found = tree.children(folder).find(|child| tree.name(*child) == name);
        at = found.unwrap_or_else(|| panic!("no {name} in {}", tree.name(at)));
    }
    at
}

pub struct Driver {
    pub app: App,
    pub ui: Ui<Msg>,
}

impl Driver {
    pub fn new() -> Driver {
        Driver::sized(Size::new(1440.0, 900.0), Privacy::open())
    }

    pub fn sized(size: Size, privacy: Privacy) -> Driver {
        let app = App::new(Handle::apart().0, privacy);
        let ui = Ui::new(size, view(&app));
        let mut driver = Driver { app, ui };
        refresh(&mut driver.app, &mut driver.ui);
        driver
    }

    pub fn reading(folder: &Path) -> Driver {
        let mut driver = Driver::new();
        driver.send(Msg::Open(folder.to_owned()));
        driver
    }

    pub fn settle(&mut self) {
        while self.app.is_busy() {
            self.app.wait_for_news();
            refresh(&mut self.app, &mut self.ui);
        }
    }

    pub fn send(&mut self, message: Msg) {
        self.app.update(message);
        refresh(&mut self.app, &mut self.ui);
        self.settle();
    }

    pub fn answer(&mut self, response: Response<Msg>) {
        for message in response.messages {
            self.send(message);
        }
    }

    pub fn press(&mut self, role: Role, name: &str) {
        let response = self.ui.activate_role(role, name);
        self.answer(response);
    }

    pub fn click_key(&mut self, key: &str) {
        let response = self.ui.click_key(key);
        self.answer(response);
    }

    pub fn loaded(&self) -> &Loaded {
        self.app.loaded.as_ref().expect("a folder has been read")
    }

    pub fn node(&self, inside: &str) -> NodeIndex {
        find(&self.loaded().tree, inside)
    }

    pub fn selected(&self) -> String {
        self.loaded().tree.path_from_root(self.loaded().selected)
    }

    pub fn on_map(&mut self, inside: &str) -> Point {
        let node = self.node(inside);
        let loaded = self.loaded();
        let place = loaded.map.rect_of(&loaded.tree, node).expect("it's on the map").center();
        let map = self.ui.rect("map");
        Point::new(map.x + place.x, map.y + place.y)
    }

    pub fn shows(&mut self, words: &str) -> bool {
        self.ui.visible_texts().iter().any(|text| text.contains(words))
    }
}
