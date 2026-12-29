//! Tells Swift or Kotlin which views of `native` elements there are and where, and hears what they say.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use guipui::geometry::Rect;
use guipui::id::NodeId;
use guipui::native::{Data, Native, NativeView, Ways};
use winit::event_loop::EventLoopProxy;

use crate::Wake;
#[cfg(target_os = "android")]
use crate::phone::android::{has_views, place, tell};
#[cfg(target_os = "ios")]
use crate::phone::native::{has_views, place, tell};

static PROXY: OnceLock<EventLoopProxy<Wake>> = OnceLock::new();

/// What a view is told. The numbers are in `Guipui.swift` and `Guipui.kt` too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Tell {
    /// The key of its element, before it's made.
    Key = 0,
    Made = 1,
    Given = 2,
    Gone = 3,
    /// Something else has the focus.
    LetGo = 4,
    /// Android's Back, to be answered with `Said::Back`.
    Back = 5,
    /// To all of them: what's drawn over them can't be clear, as with an emulator's OpenGL.
    #[cfg(target_os = "android")]
    Opaque = 6,
}

/// What a view says.
#[derive(Clone, Debug)]
pub enum Said {
    Told(String, Data),
    Focused,
    /// Whether it went back.
    Back(bool),
}

#[derive(Debug)]
pub struct Saying {
    pub view: u32,
    pub said: Said,
}

struct Known {
    view: u32,
    native: Arc<Native>,
}

#[derive(Default)]
pub struct Views {
    known: HashMap<NodeId, Known>,
    last: u32,
    placed: Vec<f32>,
    focused: Option<NodeId>,
}

pub fn hear(proxy: EventLoopProxy<Wake>) {
    let _ = PROXY.set(proxy);
}

pub fn wake(wake: Wake) {
    if let Some(proxy) = PROXY.get() {
        let _ = proxy.send_event(wake);
    }
}

/// `what` is 0 for something told by name, 1 as it's given the focus, and 2 for an answer to `Tell::Back`.
pub fn said(view: u32, what: u8, name: &str, data: Data) {
    let said = match what {
        0 => Said::Told(name.to_owned(), data),
        1 => Said::Focused,
        _ => Said::Back(data.0.first() == Some(&1)),
    };
    wake(Wake::View(Saying { view, said }));
}

impl Views {
    /// Before each frame is shown, so that they move with it. What the system counts in is `scale` to each of ours.
    pub fn arrange(&mut self, views: &[NativeView], focused: Option<NodeId>, scale: f32) {
        // On Android it's this that has frames wait for the display, so an application with views has to for all of them.
        if views.is_empty() && self.known.is_empty() && !(cfg!(target_os = "android") && has_views()) {
            return;
        }
        self.known.retain(|id, known| {
            let stays = views.iter().any(|view| view.id == *id && view.native.name == known.native.name);
            if !stays {
                tell(Tell::Gone, known.view, "", &Data::default());
            }
            stays
        });
        for view in views {
            match self.known.get_mut(&view.id) {
                Some(known) if known.native.given != view.native.given => {
                    tell(Tell::Given, known.view, "", &view.native.given);
                    known.native = view.native.clone();
                }
                Some(_) => {}
                None => {
                    self.last += 1;
                    tell(Tell::Key, self.last, view.key.as_deref().unwrap_or_default(), &Data::default());
                    tell(Tell::Made, self.last, &view.native.name, &view.native.given);
                    self.known.insert(view.id, Known { view: self.last, native: view.native.clone() });
                }
            }
        }
        let before = std::mem::replace(&mut self.focused, focused.filter(|id| self.known.contains_key(id)));
        if let Some(left) = before.filter(|_| self.focused.is_none()).and_then(|id| self.known.get(&id)) {
            tell(Tell::LetGo, left.view, "", &Data::default());
        }
        let placed = places(views, |id| self.known[&id].view, scale);
        if placed != self.placed || cfg!(target_os = "android") {
            place(&placed);
            self.placed = placed;
        }
    }

    pub fn id_of(&self, view: u32) -> Option<NodeId> {
        self.known.iter().find(|(_, known)| known.view == view).map(|(id, _)| *id)
    }

    #[cfg(target_os = "android")]
    pub fn asks_back(&self, id: NodeId) -> bool {
        let Some(known) = self.known.get(&id) else { return false };
        tell(Tell::Back, known.view, "", &Data::default());
        true
    }
}

fn ways(ways: Ways) -> f32 {
    f32::from(
        u8::from(ways.up)
            | u8::from(ways.down) << 1
            | u8::from(ways.left) << 2
            | u8::from(ways.right) << 3
            | u8::from(ways.gliding) << 4,
    )
}

/// For each: its number, where it is, how much larger than its size it's shown, that size, what's seen of it, the ways things around
/// it scroll and whether one of those glides, whether it can be used, how many things cover it and where those are.
fn places(views: &[NativeView], number: impl Fn(NodeId) -> u32, scale: f32) -> Vec<f32> {
    let rect = |rect: &Rect| [rect.x * scale, rect.y * scale, rect.width * scale, rect.height * scale];
    let mut all = Vec::new();
    for view in views {
        all.push(number(view.id) as f32);
        all.extend(rect(&view.rect));
        all.extend([view.scale, view.size.width * scale, view.size.height * scale]);
        all.extend(rect(&view.seen));
        all.extend([ways(view.ways), f32::from(u8::from(view.reachable)), view.covers.len() as f32]);
        all.extend(view.covers.iter().flat_map(rect));
    }
    all
}
