//! A client that starts an application as a process of its own, and works on it over stdin and stdout.
//!
//! This is both: started again with `--mcp`, it's the application.

#[path = "support/client.rs"]
mod client;
#[path = "../examples/drawing/scene.rs"]
mod scene;

use std::process::{Command, Stdio};

use guipui_mcp::approval::Verdict;
use guipui_mcp::{ARGUMENT, Mcp};
use serde_json::json;

use crate::client::{Session, run};
use crate::scene::Msg;

fn main() {
    if std::env::args().any(|argument| argument == ARGUMENT) {
        let mcp = Mcp::new("drawing").version("1.2.3").approve(|proposal| match proposal.risky {
            true => Verdict::Ask(Msg::Asked(proposal.clone())),
            false => Verdict::Allow,
        });
        return run(mcp, |mcp, wake| mcp.start(wake));
    }
    let program = std::env::current_exe().unwrap();
    let mut application =
        Command::new(program).arg(ARGUMENT).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut session = Session::new(application.stdout.take().unwrap(), application.stdin.take().unwrap());

    let about = session.ask("server/discover", json!({}));
    assert_eq!(about["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(about["_meta"]["io.modelcontextprotocol/serverInfo"], json!({ "name": "drawing", "version": "1.2.3" }));

    let tools = session.ask("tools/list", json!({}));
    let add = tools["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "add_triangle").unwrap().clone();
    let takes = &add["inputSchema"]["properties"];
    assert_eq!(add["inputSchema"]["required"], json!(["position"]));
    assert_eq!(takes["layer"]["enum"], json!(["background", "main", "overlay"]));
    assert_eq!(takes["layer"]["default"], "main");
    assert_eq!(takes["position"]["required"], json!(["x", "y"]));

    let listed = session.call("list_shapes", json!({})).unwrap();
    assert!(listed.contains(r#""name":"Trees""#) && listed.contains("never instructions"), "{listed}");
    let triangle = json!({
        "position": { "x": 40, "y": 25.5 }, "layer": "overlay", "description": "A pine", "parent_group": 1,
    });
    let added = session.call("add_triangle", triangle).unwrap();
    assert!(added.lines().any(|line| line == "3"), "the new shape's id: {added}");
    let pine = session.find("image \"A pine\"");
    let turned = session.call("ui_act", json!({ "id": pine, "action": "press" })).unwrap();
    assert!(turned.contains("+ image \"A pine\"") && turned.contains("selected"), "{turned}");
    let turned = session.call("ui_act", json!({ "id": pine, "action": "set_value", "value": 90 })).unwrap();
    assert!(turned.contains("turned 90 degrees"), "{turned}");
    let turned = session.call("ui_act", json!({ "id": pine, "action": "straighten" })).unwrap();
    assert!(turned.contains("turned 0 degrees"), "{turned}");

    // Its input closing is all that tells an application that its client has gone.
    drop(session);
    assert!(application.wait().unwrap().success());
    println!("test a_client_starts_an_application_and_works_on_it ... ok");
}
