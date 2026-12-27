//! JSON-RPC over a pair of streams, a message to a line. Whatever needs the interface is left for its own thread.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use serde_json::{Value as Json, json};

use crate::json::unseen;

pub(crate) const MODERN: &str = "2026-07-28";
const HANDSHAKES: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const LONGEST_LINE: u64 = 1 << 20;
const MOST_WAITING: usize = 32;
const MOST_UNSENT: usize = 256;
const LONGEST_NAME: usize = 60;
const LAST_WORDS: Duration = Duration::from_millis(200);
const TICK: Duration = Duration::from_millis(50);

pub(crate) const PARSE: i64 = -32700;
pub(crate) const INVALID: i64 = -32600;
pub(crate) const UNKNOWN_METHOD: i64 = -32601;
pub(crate) const PARAMETERS: i64 = -32602;
const VERSION: i64 = -32022;
const BUSY: i64 = -32000;

pub(crate) struct About {
    pub name: String,
    pub version: String,
    pub instructions: String,
}

impl About {
    fn server(&self) -> Json {
        json!({ "name": self.name, "version": self.version })
    }

    pub fn complete(&self, mut result: Json) -> Json {
        result["resultType"] = json!("complete");
        result["_meta"]["io.modelcontextprotocol/serverInfo"] = self.server();
        result
    }
}

pub(crate) enum Arrived {
    Joined(Arc<Link>),
    Named(u64, String),
    Asked(Request),
    Cancelled(u64, Json),
    Left(u64, bool),
}

pub(crate) struct Request {
    pub link: Arc<Link>,
    pub id: Json,
    pub method: String,
    pub params: Json,
}

pub(crate) struct Link {
    pub number: u64,
    pub launched: bool,
    pub shaken: AtomicBool,
    unsent: Mutex<Option<SyncSender<String>>>,
    sent: Mutex<Receiver<()>>,
    waiting: AtomicUsize,
    hang_up: Box<dyn Fn() + Send + Sync>,
}

impl Link {
    fn send(&self, message: &Json) {
        let mut unsent = lock(&self.unsent);
        // A client that stops reading is let go before it holds up the application.
        if unsent.as_ref().is_some_and(|unsent| unsent.try_send(message.to_string()).is_err()) {
            *unsent = None;
            (self.hang_up)();
        }
    }

    pub fn notify(&self, method: &str, params: Json) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    pub fn answer(&self, id: &Json, result: Json) {
        self.finished();
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    pub fn refuse(&self, id: &Json, code: i64, why: &str) {
        self.finished();
        self.fail(id, code, why, Json::Null);
    }

    fn fail(&self, id: &Json, code: i64, why: &str, data: Json) {
        let mut error = json!({ "code": code, "message": why });
        if !data.is_null() {
            error["data"] = data;
        }
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "error": error }));
    }

    pub fn finished(&self) {
        self.waiting.fetch_sub(1, Ordering::Relaxed);
    }

    pub fn let_go(&self) {
        *lock(&self.unsent) = None;
        lock(&self.sent).recv_timeout(LAST_WORDS).ok();
        (self.hang_up)();
    }

    pub fn is_gone(&self) -> bool {
        lock(&self.unsent).is_none()
    }

    pub fn drop_client(&self) {
        *lock(&self.unsent) = None;
        (self.hang_up)();
    }
}

pub(crate) struct Shared {
    pub about: About,
    arrived: Mutex<VecDeque<Arrived>>,
    links: AtomicU64,
    wake: Box<dyn Fn() + Send + Sync>,
    ticking: Mutex<bool>,
    ticks: Condvar,
    closed: AtomicBool,
}

pub(crate) fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Shared {
    pub fn new(about: About, wake: Box<dyn Fn() + Send + Sync>) -> Arc<Shared> {
        Arc::new(Shared {
            about,
            arrived: Mutex::default(),
            links: AtomicU64::new(0),
            wake,
            ticking: Mutex::new(false),
            ticks: Condvar::new(),
            closed: AtomicBool::new(false),
        })
    }

    pub fn wake(&self) {
        (self.wake)();
    }

    pub fn take(&self) -> VecDeque<Arrived> {
        std::mem::take(&mut *lock(&self.arrived))
    }

    fn arrive(&self, arrived: Arrived) {
        lock(&self.arrived).push_back(arrived);
        self.wake();
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    pub fn close(&self) {
        let _ticking = lock(&self.ticking);
        self.closed.store(true, Ordering::Relaxed);
        self.ticks.notify_all();
    }

    pub fn tick(self: &Arc<Shared>, wanted: bool) {
        let mut ticking = lock(&self.ticking);
        if *ticking != wanted {
            *ticking = wanted;
            self.ticks.notify_all();
        }
    }

    pub fn run_clock(self: &Arc<Shared>) {
        let shared = self.clone();
        thread::spawn(move || {
            while !shared.is_closed() {
                let mut ticking = lock(&shared.ticking);
                while !*ticking && !shared.is_closed() {
                    ticking = shared.ticks.wait(ticking).unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                drop(ticking);
                thread::sleep(TICK);
                shared.wake();
            }
        });
    }

    pub fn serve(
        self: &Arc<Shared>,
        reader: impl Read + Send + 'static,
        mut writer: impl Write + Send + 'static,
        launched: bool,
        hang_up: impl Fn() + Send + Sync + 'static,
    ) -> Arc<Link> {
        let (unsent, to_send) = sync_channel::<String>(MOST_UNSENT);
        let (writing, sent) = channel();
        let link = Arc::new(Link {
            number: self.links.fetch_add(1, Ordering::Relaxed),
            launched,
            shaken: AtomicBool::new(false),
            unsent: Mutex::new(Some(unsent)),
            sent: Mutex::new(sent),
            waiting: AtomicUsize::new(0),
            hang_up: Box::new(hang_up),
        });
        thread::spawn(move || {
            let _writing: Sender<()> = writing;
            for message in to_send {
                if writer.write_all(message.as_bytes()).and_then(|()| writer.write_all(b"\n")).is_err()
                    || writer.flush().is_err()
                {
                    break;
                }
            }
        });
        let (shared, served) = (self.clone(), link.clone());
        thread::spawn(move || {
            let mut reader = BufReader::new(reader);
            let mut line = Vec::new();
            let mut joined = false;
            loop {
                line.clear();
                let read = (&mut reader).take(LONGEST_LINE).read_until(b'\n', &mut line);
                if read.is_err() || line.is_empty() || shared.is_closed() || served.is_gone() {
                    break;
                }
                if line.len() as u64 == LONGEST_LINE && !line.ends_with(b"\n") {
                    served.fail(&Json::Null, INVALID, "the message is too long", Json::Null);
                    break;
                }
                if !line.trim_ascii().is_empty() {
                    if !joined {
                        joined = true;
                        shared.arrive(Arrived::Joined(served.clone()));
                    }
                    shared.read(&served, &line);
                }
            }
            if !joined {
                served.drop_client();
            }
            if joined || launched {
                shared.arrive(Arrived::Left(served.number, launched));
            }
        });
        link
    }

    fn read(&self, link: &Arc<Link>, line: &[u8]) {
        let Ok(message) = serde_json::from_slice::<Json>(line) else {
            return link.fail(&Json::Null, PARSE, "that isn't JSON", Json::Null);
        };
        let id = message.get("id").cloned();
        let method = message.get("method").and_then(Json::as_str);
        let params = message.get("params").cloned().unwrap_or(Json::Null);
        match (method, id) {
            // Nothing is ever asked of the client, so an answer from it means nothing.
            (None, _) if message.get("result").is_some() || message.get("error").is_some() => {}
            (Some("notifications/cancelled"), None) => {
                if let Some(id) = params.get("requestId") {
                    self.arrive(Arrived::Cancelled(link.number, id.clone()));
                }
            }
            (Some(_), None) => {}
            (Some(method), Some(id)) if id.is_string() || id.is_number() => self.asked(link, id, method, params),
            _ => link.fail(&Json::Null, INVALID, "that isn't a request", Json::Null),
        }
    }

    fn asked(&self, link: &Arc<Link>, id: Json, method: &str, params: Json) {
        let about = &self.about;
        if method == "initialize" {
            link.shaken.store(true, Ordering::Relaxed);
            self.name(link, &params["clientInfo"]);
            let wanted = params["protocolVersion"].as_str().unwrap_or_default();
            let version = HANDSHAKES.into_iter().find(|version| *version == wanted).unwrap_or(HANDSHAKES[0]);
            let result = json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": true }, "resources": { "listChanged": true } },
                "serverInfo": about.server(),
                "instructions": about.instructions,
            });
            return link.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
        }
        let shaken = link.shaken.load(Ordering::Relaxed);
        if shaken && method == "ping" {
            return link.send(&json!({ "jsonrpc": "2.0", "id": id, "result": {} }));
        }
        let meta = &params["_meta"];
        match meta["io.modelcontextprotocol/protocolVersion"].as_str() {
            Some(MODERN) if !meta["io.modelcontextprotocol/clientCapabilities"].is_object() => {
                return link.fail(&id, PARAMETERS, "_meta has to say clientCapabilities", Json::Null);
            }
            Some(MODERN) => self.name(link, &meta["io.modelcontextprotocol/clientInfo"]),
            _ if shaken => {}
            Some(version) => {
                let data = json!({ "supported": [MODERN], "requested": version });
                return link.fail(&id, VERSION, "that version of the protocol isn't supported", data);
            }
            None => return link.fail(&id, PARAMETERS, "_meta has to say protocolVersion", Json::Null),
        }
        match method {
            "server/discover" => {
                let result = about.complete(json!({
                    "supportedVersions": [MODERN],
                    "capabilities": { "tools": { "listChanged": true }, "resources": { "listChanged": true } },
                    "instructions": about.instructions,
                    "ttlMs": 3_600_000,
                    "cacheScope": "private",
                }));
                link.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
            }
            "tools/list"
            | "tools/call"
            | "resources/list"
            | "resources/templates/list"
            | "resources/read"
            | "subscriptions/listen" => {
                if link.waiting.fetch_add(1, Ordering::Relaxed) >= MOST_WAITING {
                    return link.refuse(&id, BUSY, "too many requests are waiting already");
                }
                self.arrive(Arrived::Asked(Request { link: link.clone(), id, method: method.to_owned(), params }));
            }
            _ => link.fail(&id, UNKNOWN_METHOD, "there's no such method", Json::Null),
        }
    }

    fn name(&self, link: &Link, info: &Json) {
        let Some(name) = info["name"].as_str() else { return };
        let name = name.chars().filter(|letter| !unseen(*letter)).take(LONGEST_NAME).collect();
        self.arrive(Arrived::Named(link.number, name));
    }
}
