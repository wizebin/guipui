use std::time::Duration;

use guipui::event::{Event, Key, Modifiers};
use guipui::geometry::{Point, Size};
use guipui::paint::display::Hints;
use guipui::ui::Ui;
use guipui_window::{RawButton, RawInput, RawKey};
use web_time::Instant;

use crate::app::{App, Msg};
use crate::keys::{Place, message_for};
use crate::view::{CANVAS, FRAMES, LAYER_NAME, STAGE, view};

const PACE: Duration = Duration::from_millis(4);

pub struct Session {
    pub app: App,
    modifiers: Modifiers,
    dragging: Option<Point>,
    drawn: Instant,
    behind: bool,
    followed: Option<u64>,
    renaming: Option<u64>,
}

impl Session {
    pub fn new(app: App) -> Session {
        Session {
            app,
            modifiers: Modifiers::NONE,
            dragging: None,
            drawn: Instant::now(),
            behind: false,
            followed: None,
            renaming: None,
        }
    }

    pub fn start(&mut self, ui: &mut Ui<Msg>) {
        ui.set_hints(Some(Hints::default()));
        self.show(ui);
    }

    pub fn show(&mut self, ui: &mut Ui<Msg>) {
        self.app.refresh();
        ui.set_root(view(&self.app));
        self.behind = false;
        self.drawn = Instant::now();
        self.follow_frame(ui);
        let renaming = self.app.renaming.as_ref().map(|(id, _)| *id);
        if renaming.is_some() && renaming != self.renaming {
            ui.focus_key(LAYER_NAME);
            ui.handle(Event::Key(Key::End));
        }
        self.renaming = renaming;
    }

    pub fn on_message(&mut self, ui: &mut Ui<Msg>, message: Msg) {
        let moves = matches!(message, Msg::Hover(_)) || (self.app.drawing() && matches!(message, Msg::Pointer(_)));
        self.app.update(message);
        if moves && self.drawn.elapsed() < PACE {
            self.behind = true;
        } else {
            self.show(ui);
        }
    }

    pub fn settle(&mut self, ui: &mut Ui<Msg>) {
        let stage = ui.rect_of(STAGE).map(|stage| stage.size());
        if let Some(size) = stage.filter(|size| *size != self.app.stage_size && !size_is_nothing(*size)) {
            self.app.stage_resized(size);
            self.behind = true;
        }
        if self.app.play(Instant::now()) {
            self.behind = true;
        }
        if self.behind {
            self.show(ui);
        }
    }

    /// Keeps the frame being shown in sight.
    fn follow_frame(&mut self, ui: &mut Ui<Msg>) {
        let frame = self.app.document.frames[self.app.frame].id;
        if self.followed == Some(frame) || self.app.dialog.is_some() {
            return;
        }
        if ui.scroll_to_row(FRAMES, self.app.frame) {
            self.followed = Some(frame);
        }
    }

    fn place(&self, ui: &mut Ui<Msg>) -> Place {
        if self.app.dialog.is_some()
            || ui.text_input_area().is_some()
            || ui.layout().nodes.iter().any(|node| node.focus_scope)
        {
            return Place::Busy;
        }
        match ui.focused_key().as_deref() {
            None if ui.focused().is_none() => Place::Stage,
            Some(CANVAS) => Place::Stage,
            _ => Place::Control,
        }
    }

    pub fn raw(&mut self, ui: &mut Ui<Msg>, input: &RawInput) -> bool {
        match input {
            RawInput::Focus(_) => {
                self.modifiers = Modifiers::NONE;
                self.app.grabbing = false;
                self.dragging = None;
                self.behind = true;
                false
            }
            RawInput::Button { button: RawButton::Middle, down, position, .. } => {
                let over_stage = ui.rect_of(STAGE).is_some_and(|stage| stage.contains(*position));
                self.dragging = (*down && over_stage && self.app.dialog.is_none()).then_some(*position);
                true
            }
            RawInput::Pointer { position } => {
                let Some(from) = self.dragging.replace(*position) else {
                    self.dragging = None;
                    return false;
                };
                self.on_message(ui, Msg::Pan(*position - from));
                true
            }
            RawInput::Key { key, down, repeat, text, .. } => {
                self.space(ui, *key, *down, text.as_deref()) || self.key(ui, *key, *down, *repeat)
            }
            _ => false,
        }
    }

    fn space(&mut self, ui: &mut Ui<Msg>, key: RawKey, down: bool, text: Option<&str>) -> bool {
        if key == RawKey::Known(Key::Space) {
            let pressed = down && text == Some(" ") && self.place(ui) != Place::Busy;
            if self.app.grabbing != pressed {
                self.app.grabbing = pressed;
                self.show(ui);
            }
            return pressed;
        }
        false
    }

    fn key(&mut self, ui: &mut Ui<Msg>, key: RawKey, down: bool, repeat: bool) -> bool {
        match key {
            RawKey::Shift => self.modifiers.shift = down,
            RawKey::Control => self.modifiers.control = down,
            RawKey::Alt => self.modifiers.alt = down,
            RawKey::Meta => self.modifiers.meta = down,
            _ if down => {
                let place = self.place(ui);
                if let Some(message) = message_for(key, self.modifiers, repeat, place) {
                    self.on_message(ui, message);
                    return true;
                }
            }
            _ => {}
        }
        false
    }
}

fn size_is_nothing(size: Size) -> bool {
    size.width < 1.0 || size.height < 1.0
}
