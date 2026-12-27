use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use guipui::geometry::Size;
use guipui::ui::{Options, Ui};
use guipui_mcp::{Incoming, Mcp};
use serde_json::{Value as Json, json};

use crate::scene::{Msg, Scene};

const PATIENCE: Duration = Duration::from_secs(20);

pub fn run(mcp: Mcp<Msg>, start: impl FnOnce(Mcp<Msg>, Box<dyn Fn() + Send + Sync>) -> Incoming<Msg>) {
    let (wake, woken) = channel();
    let mut incoming = start(
        mcp.on_change(Msg::Clients),
        Box::new(move || {
            wake.send(()).ok();
        }),
    );
    let mut scene = Scene::new();
    let mut ui = Ui::new(Size::new(640.0, 420.0), scene.view())
        .with_options(Options { tab_moves_focus: true, ..Options::default() });
    while !scene.quit {
        woken.recv_timeout(Duration::from_millis(20)).ok();
        for message in incoming(&mut ui) {
            scene.handle(&mut ui, message);
        }
        scene.work();
    }
}

pub struct Session {
    writer: Box<dyn Write + Send>,
    messages: Receiver<Json>,
    pub notices: Vec<Json>,
    next: u64,
}

impl Session {
    pub fn new(reader: impl Read + Send + 'static, writer: impl Write + Send + 'static) -> Session {
        let (send, messages) = channel();
        thread::spawn(move || {
            for line in BufReader::new(reader).lines().map_while(Result::ok) {
                let message = serde_json::from_str(&line).unwrap_or_else(|_| panic!("not JSON: {line}"));
                if send.send(message).is_err() {
                    break;
                }
            }
        });
        Session { writer: Box::new(writer), messages, notices: Vec::new(), next: 0 }
    }

    pub fn write(&mut self, line: &str) {
        self.writer.write_all(line.as_bytes()).unwrap();
        self.writer.write_all(b"\n").unwrap();
        self.writer.flush().unwrap();
    }

    pub fn send(&mut self, method: &str, mut params: Json) -> u64 {
        self.next += 1;
        let meta = &mut params["_meta"];
        meta["io.modelcontextprotocol/protocolVersion"] = json!("2026-07-28");
        meta["io.modelcontextprotocol/clientCapabilities"] = json!({});
        meta["io.modelcontextprotocol/clientInfo"] = json!({ "name": "tester", "version": "1" });
        let id = self.next;
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string());
        id
    }

    pub fn next(&mut self) -> Json {
        self.messages.recv_timeout(PATIENCE).expect("the application answers")
    }

    pub fn answer(&mut self, id: u64) -> Json {
        loop {
            let message = self.next();
            if message["id"] == json!(id) && message.get("method").is_none() {
                return message;
            }
            self.notices.push(message);
        }
    }

    pub fn ask(&mut self, method: &str, params: Json) -> Json {
        let id = self.send(method, params);
        let answer = self.answer(id);
        assert!(answer.get("error").is_none(), "{answer}");
        assert_eq!(answer["result"]["resultType"], "complete");
        answer["result"].clone()
    }

    pub fn call(&mut self, tool: &str, arguments: Json) -> Result<String, String> {
        let id = self.send_call(tool, arguments);
        self.called(id)
    }

    pub fn send_call(&mut self, tool: &str, arguments: Json) -> u64 {
        self.send("tools/call", json!({ "name": tool, "arguments": arguments }))
    }

    pub fn called(&mut self, id: u64) -> Result<String, String> {
        let answer = self.answer(id);
        let words = answer["result"]["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{answer}")).to_owned();
        if answer["result"]["isError"] == json!(true) { Err(words) } else { Ok(words) }
    }

    pub fn find(&mut self, words: &str) -> String {
        let outline = self.call("ui_read", json!({})).unwrap();
        let line = outline.lines().find(|line| line.contains(words)).unwrap_or_else(|| panic!("{words}: {outline}"));
        line.split_once('[').and_then(|(_, rest)| rest.split_once(']')).unwrap().0.to_owned()
    }
}
