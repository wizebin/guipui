use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use guipui_window::app::Handle;
use web_time::Instant;

use crate::app::Msg;
use crate::arrange::{Arranged, Choices};
use crate::highlight::{Highlight, Query};
use crate::privacy::Privacy;
use crate::scan::{Progress, Stopped, scan, threads};
use crate::tree::{NodeIndex, Tree};

const TICK: Duration = Duration::from_millis(100);

pub type Asked = u64;

pub struct Reading {
    pub tree: Arc<Tree>,
    pub arranged: Arc<Arranged>,
    pub highlight: Option<Arc<Highlight>>,
    pub query: Query,
    pub took: Duration,
}

pub enum News {
    Read(Asked, Result<Reading, Stopped>),
    Arranged(Asked, Arc<Arranged>, Option<Arc<Highlight>>),
    Lit(Asked, Option<Arc<Highlight>>),
}

/// What's too slow for the window to wait for. What came of it is in `news` once `Msg::News` says so.
pub struct Office {
    pub handle: Handle<Msg>,
    sender: Sender<News>,
    pub news: Receiver<News>,
}

pub enum Task {
    Whole(PathBuf),
    Part(Arc<Tree>, NodeIndex),
}

fn lit(tree: &Tree, arranged: &Arranged, query: &Query) -> Option<Arc<Highlight>> {
    (!query.is_empty()).then(|| Arc::new(Highlight::new(tree, arranged, query)))
}

fn read(task: Task, privacy: Privacy, progress: &Progress) -> Result<Tree, Stopped> {
    match task {
        Task::Whole(root) => scan(&root, &privacy.for_scan_of(&root), progress, threads()),
        Task::Part(tree, folder) => {
            let path = tree.path(folder);
            let newer = scan(&path, &privacy.for_scan_of(&path), progress, threads())?;
            Ok(tree.with_folder(folder, &newer))
        }
    }
}

impl Office {
    pub fn new(handle: Handle<Msg>) -> Office {
        let (sender, news) = channel();
        Office { handle, sender, news }
    }

    fn work(&self, work: impl FnOnce() -> News + Send + 'static) {
        let sender = self.sender.clone();
        self.handle.work(move || {
            // With the window gone there's no one to tell.
            sender.send(work()).ok();
            Msg::News
        });
    }

    pub fn tick(&self, asked: Asked) {
        self.handle.send_after(TICK, Msg::Tick(asked));
    }

    pub fn read(
        &self,
        asked: Asked,
        task: Task,
        privacy: Privacy,
        choices: Choices,
        query: Query,
        progress: Arc<Progress>,
    ) {
        self.tick(asked);
        self.work(move || {
            let started = Instant::now();
            let reading = read(task, privacy, &progress).map(|tree| {
                let arranged = Arc::new(Arranged::new(&tree, choices));
                let highlight = lit(&tree, &arranged, &query);
                Reading { tree: Arc::new(tree), arranged, highlight, query, took: started.elapsed() }
            });
            News::Read(asked, reading)
        });
    }

    pub fn arrange(&self, asked: Asked, tree: Arc<Tree>, choices: Choices, query: Query) {
        self.work(move || {
            let arranged = Arc::new(Arranged::new(&tree, choices));
            let highlight = lit(&tree, &arranged, &query);
            News::Arranged(asked, arranged, highlight)
        });
    }

    pub fn light(&self, asked: Asked, tree: Arc<Tree>, arranged: Arc<Arranged>, query: Query) {
        self.work(move || News::Lit(asked, lit(&tree, &arranged, &query)));
    }
}
