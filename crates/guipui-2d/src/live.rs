//! What goes on by itself in a window: a game, a simulation, a drawing.

use std::ops::{Deref, DerefMut};
use std::time::Duration;

use guipui::element::{Element, stack};
use guipui::file::File;
use guipui::geometry::{Point, Size};
use guipui::paint::image::ImageId;
use guipui::platform::Preferences;
use guipui::ui::Ui;
use guipui_window::app::{App, Handle, run_app};
use guipui_window::held::{Input, Moves, Steps};
use guipui_window::link::Link;
use guipui_window::multi_window::Windows;
use guipui_window::pad::Pad;
use guipui_window::started::Started;
#[cfg(feature = "tray")]
use guipui_window::tray::TrayEvent;
use guipui_window::{Closing, RawInput, RunError, Showing, Viewport, Window};

use crate::camera::Camera;
use crate::frame::Frame;
use crate::scene::{Scene, scene};

/// An application with a scene behind its interface. It's stepped and drawn by itself, and `view` is asked again after each
/// frame, so it can show whatever the steps change. Its `App::show`, `moves` and `frame` aren't asked, as these are in their
/// place.
pub trait Live: App {
    /// What happens in a sixtieth of a second, or as `steps` says. It's called as often as that on every screen.
    fn step(&mut self, input: &Input);

    /// Everything in the scene, as it is now.
    fn draw(&self, frame: &mut Frame);

    /// When there are steps. It's drawn again after each message too, whatever this says.
    fn goes_on(&self) -> Moves {
        Moves::Always
    }

    /// How many steps there are in a second. Asked once.
    fn steps(&self) -> f32 {
        60.0
    }
}

/// A `Live` as an application, which `run_live` makes, and which tests give to a `Bench`.
pub struct Running<Own: Live> {
    own: Own,
    scene: Scene,
    steps: Steps,
    stepped: u64,
}

pub fn live<Own: Live>(own: Own) -> Running<Own> {
    Running { steps: Steps::per_second(own.steps()), own, scene: Scene::default(), stepped: 0 }
}

/// Opens a window and runs it until it closes. `make` is as for `run_app`.
pub fn run_live<Own: Live>(
    window: Window,
    make: impl FnOnce(Handle<Own::Message>, &mut Window) -> Own,
) -> Result<(), RunError> {
    run_app(window, |handle, window| live(make(handle, window)))
}

impl<Own: Live> Deref for Running<Own> {
    type Target = Own;

    fn deref(&self) -> &Own {
        &self.own
    }
}

impl<Own: Live> DerefMut for Running<Own> {
    fn deref_mut(&mut self) -> &mut Own {
        &mut self.own
    }
}

impl<Own: Live> App for Running<Own> {
    type Message = Own::Message;

    fn view(&self) -> Element<Own::Message> {
        stack().fill().child(scene(&self.scene)).child(self.own.view())
    }

    fn update(&mut self, message: Own::Message, ui: &mut Ui<Own::Message>) {
        self.own.update(message, ui);
    }

    fn show(&mut self, ui: &mut Ui<Own::Message>) {
        let frame = Frame::new(ui.room().size(), ui.scale())
            .timed((self.stepped as f64 * f64::from(self.steps.each())) as f32, self.steps.ahead());
        self.scene.take(frame, |frame| self.own.draw(frame));
        ui.set_root(self.view());
    }

    fn opened(&mut self, ui: &mut Ui<Own::Message>) {
        self.own.opened(ui);
    }

    fn tick(&self) -> Option<Duration> {
        self.own.tick()
    }

    fn idle(&mut self, ui: &mut Ui<Own::Message>) -> bool {
        self.own.idle(ui)
    }

    fn moves(&self) -> Moves {
        self.own.goes_on()
    }

    fn frame(&mut self, seconds: f32, input: &mut Input, _ui: &mut Ui<Own::Message>) -> bool {
        let (own, stepped) = (&mut self.own, &mut self.stepped);
        self.steps.take(seconds, input, |input| {
            // One that ended in the step before has no more.
            if own.goes_on() != Moves::Never {
                own.step(input);
                *stepped += 1;
            }
        });
        true
    }

    fn incoming(&mut self, ui: &mut Ui<Own::Message>) -> Vec<Own::Message> {
        self.own.incoming(ui)
    }

    fn dropped(&mut self, file: File, ui: &mut Ui<Own::Message>) {
        self.own.dropped(file, ui);
    }

    fn close_requested(&mut self, why: Closing, ui: &mut Ui<Own::Message>) -> bool {
        self.own.close_requested(why, ui)
    }

    fn closing(&mut self, ui: &mut Ui<Own::Message>) {
        self.own.closing(ui);
    }

    fn preferences(&mut self, preferences: &Preferences) -> Option<Own::Message> {
        self.own.preferences(preferences)
    }

    fn link(&mut self, link: &Link, ui: &mut Ui<Own::Message>) {
        self.own.link(link, ui);
    }

    fn started_again(&mut self, started: &Started, ui: &mut Ui<Own::Message>) {
        self.own.started_again(started, ui);
    }

    fn resized(&mut self, size: Size, ui: &mut Ui<Own::Message>) -> bool {
        self.own.resized(size, ui);
        true
    }

    fn showing(&mut self, showing: Showing, ui: &mut Ui<Own::Message>) {
        self.own.showing(showing, ui);
    }

    fn address(&self) -> Option<Link> {
        self.own.address()
    }

    fn pads(&mut self, pads: &[Pad], ui: &mut Ui<Own::Message>) -> bool {
        self.own.pads(pads, ui)
    }

    fn raw(&mut self, input: &RawInput, ui: &mut Ui<Own::Message>) -> bool {
        self.own.raw(input, ui)
    }

    fn windows(&mut self, windows: &mut Windows<Own::Message>) {
        self.own.windows(windows);
    }

    fn viewports(&mut self) -> Vec<(ImageId, Box<dyn Viewport>)> {
        self.own.viewports()
    }

    #[cfg(feature = "tray")]
    fn tray(&mut self, event: TrayEvent, ui: &mut Ui<Own::Message>) {
        self.own.tray(event, ui);
    }
}

impl Camera {
    /// Where in the scene the pointer is, if there has been one.
    pub fn pointer(&self, input: &Input) -> Option<Point> {
        Some(self.place_of(input.pointer()?, input.size(), input.scale()))
    }
}
