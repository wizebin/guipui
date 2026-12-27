//! A drawing that an AI can work on beside a person.
//!
//! Have a client start it with `cargo run -p guipui-mcp --example drawing -- --mcp`, or run it and attach with
//! `cargo run -p guipui-mcp -- attach drawing`.

mod scene;

use std::cell::RefCell;
use std::rc::Rc;

use guipui_mcp::Mcp;
use guipui_mcp::approval::{Proposal, Verdict};
use guipui_window::{Hooks, Request, RunError, Window, run_hooked};

use crate::scene::{Msg, Scene};

fn approve(proposal: &Proposal) -> Verdict<Msg> {
    if proposal.risky { Verdict::Ask(Msg::Asked(proposal.clone())) } else { Verdict::Allow }
}

fn main() -> Result<(), RunError> {
    let scene = Rc::new(RefCell::new(Scene::new()));
    let window = Window { title: "Drawing".to_owned(), width: 640, height: 420, ..Window::default() };
    let root = scene.borrow().view();
    let (handling, working) = (scene.clone(), scene);
    run_hooked(
        window,
        root,
        move |ui, message| handling.borrow_mut().handle(ui, message),
        |waker| {
            let quitting = waker.clone();
            let mcp = Mcp::new("drawing").attachable(true).approve(approve).on_change(Msg::Clients);
            Hooks {
                incoming: Some(mcp.start(move || waker.wake())),
                idle: Some(Box::new(move |_ui| {
                    let mut scene = working.borrow_mut();
                    scene.work();
                    if scene.quit {
                        quitting.request(Request::Close);
                    }
                })),
                ..Hooks::default()
            }
        },
    )
}
