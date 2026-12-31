use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Chosen {
    Command(String),
    Apart(String),
    Quit,
}

#[derive(Default)]
pub(crate) struct Items;

impl Items {
    pub fn forget(&mut self, _command: &str) {}

    pub fn update<M: Clone + 'static>(&mut self, _ui: &mut Ui<M>) {}
}

pub(crate) fn listen(_send: impl Fn(Chosen) + Send + Sync + 'static) {}
