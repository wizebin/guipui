use guipui::geometry::Rect;
use guipui::ui::Ui;

use crate::menus::items::Items;
use crate::tray::Tray;

pub(crate) fn listen(_send: impl Fn(Option<Rect>) + Send + Sync + 'static) {}

pub(crate) struct Shown {
    pub items: Items,
}

impl Shown {
    pub fn show<M: Clone + 'static>(_look: Tray, _ui: &mut Ui<M>) -> Result<Shown, String> {
        Err("a page has no tray".to_owned())
    }

    pub fn change<M: Clone + 'static>(&mut self, _look: Tray, _ui: &mut Ui<M>) {}

    pub fn hears(&self) -> bool {
        false
    }

    pub fn place(&self) -> Option<Rect> {
        None
    }
}
