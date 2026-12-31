use guipui::geometry::Rect;
use guipui::ui::Ui;
use tray_icon::menu::ContextMenu;
use tray_icon::{Icon as SystemIcon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::Icon;
use crate::menus::items::Items;
use crate::tray::Tray;

fn place(rect: &tray_icon::Rect) -> Option<Rect> {
    let (position, size) = (rect.position, rect.size);
    let place = Rect::new(position.x as f32, position.y as f32, size.width as f32, size.height as f32);
    (!place.is_empty()).then_some(place)
}

fn drawn(icon: &Icon) -> Option<SystemIcon> {
    SystemIcon::from_rgba(icon.rgba.clone(), icon.width, icon.height).ok()
}

pub(crate) fn listen(send: impl Fn(Option<Rect>) + Send + Sync + 'static) {
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click { rect, button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event
        {
            send(place(&rect));
        }
    }));
}

pub(crate) struct Shown {
    look: Tray,
    system: TrayIcon,
    pub items: Items,
}

impl Shown {
    pub fn show<M: Clone + 'static>(look: Tray, ui: &mut Ui<M>) -> Result<Shown, String> {
        let mut items = Items::apart();
        let builder = TrayIconBuilder::new().with_id(look.name.clone()).with_tooltip(look.hint());
        let mut builder = builder.with_menu_on_left_click(!look.hears_presses);
        if let Some(menu) = &look.menu {
            let menu = items.fill(menu);
            items.update(ui);
            builder = builder.with_menu(Box::new(menu));
        }
        let system = builder.build().map_err(|error| error.to_string())?;
        let shown = Shown { look, system, items };
        shown.draw();
        shown.write();
        Ok(shown)
    }

    pub fn change<M: Clone + 'static>(&mut self, look: Tray, ui: &mut Ui<M>) {
        let before = std::mem::replace(&mut self.look, look);
        if (&before.icon, before.template) != (&self.look.icon, self.look.template) {
            self.draw();
        }
        if before.menu != self.look.menu {
            self.items = Items::apart();
            let menu = self.look.menu.as_ref().map(|menu| Box::new(self.items.fill(menu)) as Box<dyn ContextMenu>);
            self.items.update(ui);
            self.system.set_menu(menu);
        }
        if before.hears_presses != self.look.hears_presses {
            self.system.set_show_menu_on_left_click(!self.look.hears_presses);
        }
        if (&before.name, &before.words) != (&self.look.name, &self.look.words) {
            self.write();
        }
    }

    pub fn hears(&self) -> bool {
        self.look.hears_presses || self.look.menu.is_none()
    }

    fn draw(&self) {
        let icon = drawn(&self.look.icon);
        #[cfg(target_os = "macos")]
        if self.look.template {
            self.system.set_icon_templated(icon).ok();
            return;
        }
        self.system.set_icon(icon).ok();
    }

    fn write(&self) {
        // Linux calls it by its title, so it can't be left without one.
        let bare = if cfg!(target_os = "linux") { &self.look.name } else { "" };
        self.system.set_title(Some(self.look.words.as_deref().unwrap_or(bare)));
        self.system.set_tooltip(Some(self.look.hint())).ok();
    }

    pub fn place(&self) -> Option<Rect> {
        self.system.rect().as_ref().and_then(place)
    }
}
