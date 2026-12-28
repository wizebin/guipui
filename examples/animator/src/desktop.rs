use guipui::element::Element;
use guipui::file::File;
use guipui::ui::Ui;
use guipui_window::app::{Handle, run_app};
use guipui_window::dialog::Dialog as FileDialog;
use guipui_window::{Closing, RawInput, Request, RunError, Window};

use crate::app::{Dialog, Effect, Msg, News, Purpose};
use crate::format::{EXTENSION, load};
use crate::platform::{Work, choose_place, first};
use crate::session::Session;
use crate::view::{THEME, view};

struct Desktop {
    session: Session,
    handle: Handle<Msg>,
    work: Work,
    title: String,
}

impl Desktop {
    fn carry_out(&mut self) {
        for effect in std::mem::take(&mut self.session.app.effects) {
            match effect {
                Effect::Ask { purpose, name } => self.ask(purpose, &name),
                Effect::Load(file) => {
                    self.handle.work(move || Msg::News(News::Loaded { result: load(&file), file }));
                }
                Effect::Save { project, file } => self.work.save(project, file),
                Effect::Export { order, watch } => self.work.export(order, watch),
                Effect::Play { started, rate } => self.work.play(started, rate),
                Effect::Close => self.handle.request(Request::Close),
            }
        }
        if self.session.app.playing.is_none() {
            self.work.stop_playing();
        }
        let title = self.session.app.title();
        if title != self.title {
            self.handle.request(Request::Title(title.clone()));
            self.title = title;
        }
    }

    fn ask(&self, purpose: Purpose, name: &str) {
        let (kind, extension) = match &purpose {
            Purpose::Open | Purpose::Save => ("Flipbook", EXTENSION),
            Purpose::Export { kind, .. } => (kind.name(), kind.extension()),
        };
        let dialog = FileDialog::new().kind(kind, &[extension]).name(name);
        if purpose != Purpose::Open {
            return choose_place(dialog, purpose, name, &self.handle);
        }
        let Some(waker) = self.handle.waker() else { return };
        let handle = self.handle.clone();
        dialog.open(waker, move |file| handle.send(Msg::News(News::Picked { purpose, file })));
    }
}

impl guipui_window::app::App for Desktop {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        view(&self.session.app)
    }

    fn update(&mut self, message: Msg, ui: &mut Ui<Msg>) {
        if let Msg::News(News::Tick) = message {
            return self.work.tick();
        }
        self.session.on_message(ui, message);
        self.carry_out();
    }

    /// The session shows itself, as it isn't drawn for every move of a brush.
    fn show(&mut self, _ui: &mut Ui<Msg>) {}

    fn opened(&mut self, ui: &mut Ui<Msg>) {
        self.session.start(ui);
    }

    fn idle(&mut self, ui: &mut Ui<Msg>) -> bool {
        if matches!(self.session.app.dialog, Some(Dialog::Exporting { .. })) {
            self.session.show(ui);
        }
        self.session.settle(ui);
        self.carry_out();
        false
    }

    fn raw(&mut self, input: &RawInput, ui: &mut Ui<Msg>) -> bool {
        let kept = self.session.raw(ui, input);
        self.carry_out();
        kept
    }

    fn close_requested(&mut self, _why: Closing, ui: &mut Ui<Msg>) -> bool {
        let closes = !self.session.app.unsaved();
        if !closes {
            self.update(Msg::Close, ui);
        }
        closes
    }

    fn dropped(&mut self, file: File, ui: &mut Ui<Msg>) {
        self.update(Msg::OpenFile(file), ui);
    }

    fn closing(&mut self, _ui: &mut Ui<Msg>) {
        self.work.close();
    }
}

pub fn open_window() -> Result<(), RunError> {
    let window = Window { width: 1360, height: 860, background: THEME.background, ..Window::default() };
    run_app(window, |handle, window| {
        let mut session = Session::new(first());
        let title = session.app.title();
        window.title.clone_from(&title);
        session.app.refresh();
        Desktop { session, work: Work::new(handle.clone()), handle, title }
    })
}
