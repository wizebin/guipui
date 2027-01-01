use crate::access::{AccessAction, AccessNode, Refusal, Role};
use crate::event::{Direction, Event, Key, PointerId, PointerKind, Response, steer};
use crate::geometry::{Point, Rect};
use crate::ui::Ui;
use crate::ui::layout::{Content, Node};

pub const FRAME: f32 = 1.0 / 60.0;

impl<M: Clone + 'static> Ui<M> {
    /// By its key, or that of the component it is.
    ///
    /// Needs the `testing` feature.
    pub fn find(&mut self, key: &str) -> Option<&Node<M>> {
        self.layout().find(key)
    }

    /// Panics if there's none, as do the rest here that take a key.
    ///
    /// Needs the `testing` feature.
    pub fn rect(&mut self, key: &str) -> Rect {
        self.find(key).unwrap_or_else(|| panic!("no node keyed {key:?}")).rect
    }

    /// Needs the `testing` feature.
    pub fn point_on(&mut self, key: &str) -> Point {
        let layout = self.layout();
        let node = layout.find(key).unwrap_or_else(|| panic!("no node keyed {key:?}"));
        let (index, seen) = (layout.index[&node.id], node.rect.intersect(&node.own_clip()));
        assert!(self.is_shown(index), "{key:?} is scrolled or clipped out of view");
        let shown = self.middle_that_shows(index, seen);
        shown.unwrap_or_else(|| panic!("{key:?} is on a panel that nothing shows, or is round the back of something"))
    }

    /// Presses and lets go of the mouse there.
    ///
    /// Needs the `testing` feature.
    pub fn click(&mut self, position: Point) -> Response<M> {
        let pointer = PointerId::MOUSE;
        let mut response = self.handle(Event::PointerDown { pointer, position, kind: PointerKind::Mouse });
        response.merge(self.handle(Event::PointerUp { pointer, position }));
        response
    }

    /// Needs the `testing` feature.
    pub fn click_key(&mut self, key: &str) -> Response<M> {
        let position = self.point_on(key);
        self.click(position)
    }

    /// Needs the `testing` feature.
    pub fn hover_key(&mut self, key: &str) -> Response<M> {
        let position = self.point_on(key);
        self.hover(position)
    }

    /// Points a mouse somewhere, without pressing.
    ///
    /// Needs the `testing` feature.
    pub fn hover(&mut self, position: Point) -> Response<M> {
        self.handle(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse })
    }

    /// Needs the `testing` feature.
    pub fn scroll_by(&mut self, position: Point, delta_y: f32) -> Response<M> {
        self.handle(Event::Scroll { position, delta: Point::new(0.0, delta_y) })
    }

    /// With a finger, over this many frames.
    ///
    /// Needs the `testing` feature.
    pub fn drag(&mut self, from: Point, to: Point, frames: usize) -> Response<M> {
        self.dragged(PointerId(1), PointerKind::Touch, from, to, frames)
    }

    fn dragged(&mut self, pointer: PointerId, kind: PointerKind, from: Point, to: Point, frames: usize) -> Response<M> {
        let mut response = self.handle(Event::PointerDown { pointer, position: from, kind });
        for frame in 1..=frames {
            let progress = frame as f32 / frames as f32;
            let position = Point::new(from.x + (to.x - from.x) * progress, from.y + (to.y - from.y) * progress);
            response.merge(self.handle(Event::PointerMove { pointer, position, kind }));
            let _ = self.tick(FRAME);
        }
        response.merge(self.handle(Event::PointerUp { pointer, position: to }));
        response
    }

    /// The first with this role and name that can be reached, or else the first there is.
    ///
    /// Needs the `testing` feature.
    pub fn by_role(&mut self, role: Role, name: &str) -> AccessNode {
        let mut tree = self.access_tree();
        tree.sort_by_key(|node| node.blocked);
        let exact = tree.iter().find(|node| node.role == role && node.name == name);
        let pressed = |node: &&AccessNode| {
            let presses = matches!(node.role, Role::ComboBox | Role::TreeItem) && node.pressable;
            role == Role::Button && presses && node.name == name
        };
        let found = exact.or_else(|| tree.iter().find(pressed));
        found.cloned().unwrap_or_else(|| {
            let known: Vec<String> = tree.iter().map(|node| format!("{:?} {:?}", node.role, node.name)).collect();
            panic!("no {role:?} named {name:?} among {known:?}")
        })
    }

    /// Presses it as a screen reader would. Panics when a dialog is over it, or when there are several and only luck
    /// would say which.
    ///
    /// Needs the `testing` feature.
    pub fn activate_role(&mut self, role: Role, name: &str) -> Response<M> {
        let node = self.by_role(role, name);
        let alike = |other: &&AccessNode| other.role == node.role && other.name == name && !other.blocked;
        let several = self.access_tree().iter().filter(alike).count();
        assert!(several < 2, "{several} are a {role:?} named {name:?}: press one by its key");
        match self.perform(node.id, &AccessAction::Activate) {
            Ok(response) => response,
            Err(Refusal::Disabled) => Response::ignored(),
            Err(why) => panic!("{role:?} {name:?} can't be pressed: {why}"),
        }
    }

    /// Into whatever has the focus.
    ///
    /// Needs the `testing` feature.
    pub fn type_text(&mut self, text: &str) -> Response<M> {
        self.handle(Event::Text(text.to_owned()))
    }

    /// As a window does it: Space and letters are typed, and what nothing takes as a key steers the focus, presses or goes
    /// back. Hold others with `set_modifiers`.
    ///
    /// Needs the `testing` feature.
    pub fn press(&mut self, key: Key) -> Response<M> {
        let held = self.modifiers;
        let typed = match key {
            Key::Space => Some(" ".to_owned()),
            Key::Character(letter) if held.shift => Some(letter.to_uppercase().collect()),
            Key::Character(letter) => Some(letter.to_string()),
            _ => None,
        };
        if let Some(typed) = typed.filter(|_| !held.control && !held.meta && !held.alt) {
            return self.handle(Event::Text(typed));
        }
        let response = self.handle(Event::Key(key));
        match steer(key).filter(|_| !response.consumed) {
            Some(steered) => self.handle(steered),
            None => response,
        }
    }

    /// With a mouse, over this many frames.
    ///
    /// Needs the `testing` feature.
    pub fn drag_mouse(&mut self, from: Point, to: Point, frames: usize) -> Response<M> {
        self.dragged(PointerId::MOUSE, PointerKind::Mouse, from, to, frames)
    }

    /// As an arrow key or a controller steers the focus.
    ///
    /// Needs the `testing` feature.
    pub fn nav(&mut self, direction: Direction) -> Response<M> {
        self.handle(Event::Nav(direction))
    }

    /// Presses whatever has the focus.
    ///
    /// Needs the `testing` feature.
    pub fn activate(&mut self) -> Response<M> {
        self.handle(Event::Activate)
    }

    /// Lets time go by a frame at a time, and returns the messages that raised.
    ///
    /// Needs the `testing` feature.
    pub fn run(&mut self, seconds: f32) -> Vec<M> {
        (0..(seconds / FRAME).round() as usize).flat_map(|_| self.tick(FRAME)).collect()
    }

    /// How far the region with this key is scrolled.
    ///
    /// Needs the `testing` feature.
    pub fn scroll_offset(&mut self, key: &str) -> f64 {
        self.find(key).and_then(|node| node.scroll).unwrap_or_else(|| panic!("{key:?} doesn't scroll")).offset
    }

    /// All the words in view, in the order they're painted. A password is the dots that are shown for it.
    ///
    /// Needs the `testing` feature.
    pub fn visible_texts(&mut self) -> Vec<String> {
        let shown = self.all_shown();
        let nodes = &self.layout().nodes;
        let words = shown.into_iter().filter_map(|index| match &nodes[index].content {
            Content::Input(content) if content.masked => Some(content.shown().text.to_string()),
            _ => nodes[index].text().map(str::to_owned),
        });
        words.collect()
    }
}
