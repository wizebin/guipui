use guipui::menu::Menu;
use muda::Submenu;
#[cfg(target_os = "macos")]
use muda::accelerator::{Key as MenuKey, KeyAccelerator, Modifiers};
#[cfg(target_os = "macos")]
use muda::{AboutMetadata, MenuItem, PredefinedMenuItem};
#[cfg(windows)]
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

use crate::MenuWords;
use crate::menus::items::Items;
#[cfg(target_os = "macos")]
use crate::menus::items::QUIT;

pub(crate) struct Bar {
    menu: muda::Menu,
    pub items: Items,
}

#[cfg(target_os = "macos")]
fn append(menu: &Submenu, items: &[&dyn muda::IsMenuItem]) {
    menu.append_items(items).ok();
}

#[cfg(target_os = "macos")]
fn application_menu(words: &MenuWords) -> Submenu {
    // The system's own Quit leaves at once, and this one asks the application first.
    let key = KeyAccelerator::new(Modifiers::META, MenuKey::Character("q".into()));
    let quit = MenuItem::with_id(QUIT, &words.quit, true, None);
    quit.set_key_accelerator(Some(key)).ok();
    let menu = Submenu::new("", true);
    append(
        &menu,
        &[
            &PredefinedMenuItem::about(Some(&words.about), Some(AboutMetadata::default())),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(Some(&words.services)),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some(&words.hide)),
            &PredefinedMenuItem::hide_others(Some(&words.hide_others)),
            &PredefinedMenuItem::show_all(Some(&words.show_all)),
            &PredefinedMenuItem::separator(),
            &quit,
        ],
    );
    menu
}

#[cfg(target_os = "macos")]
fn window_menu(words: &MenuWords) -> Submenu {
    let menu = Submenu::new(&words.window, true);
    append(
        &menu,
        &[
            &PredefinedMenuItem::minimize(Some(&words.minimize)),
            &PredefinedMenuItem::maximize(Some(&words.zoom)),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::fullscreen(Some(&words.fullscreen)),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::bring_all_to_front(Some(&words.bring_all_to_front)),
        ],
    );
    menu
}

impl Bar {
    pub fn show(
        menus: &[Menu],
        #[cfg_attr(windows, expect(unused_variables))] words: &MenuWords,
        window: &dyn Window,
    ) -> Bar {
        let bar = muda::Menu::new();
        let mut items = Items::default();
        let mut shown: Vec<Submenu> = menus.iter().map(|menu| items.fill(menu)).collect();
        #[cfg(target_os = "macos")]
        {
            let windows = window_menu(words);
            let help = menus.last().is_some_and(|menu| menu.is_help);
            shown.insert(shown.len() - usize::from(help), windows.clone());
            shown.insert(0, application_menu(words));
            shown.iter().for_each(|menu| {
                bar.append(menu).ok();
            });
            bar.init_for_nsapp();
            windows.set_as_windows_menu_for_nsapp();
            let _ = window;
        }
        #[cfg(windows)]
        {
            shown.drain(..).for_each(|menu| {
                bar.append(&menu).ok();
            });
            if let Some(handle) = handle(window) {
                // SAFETY: the window is open, and it closes only after the bar has gone.
                unsafe { bar.init_for_hwnd(handle) }.ok();
            }
        }
        Bar { menu: bar, items }
    }

    pub fn hide(&self, window: &dyn Window) {
        #[cfg(target_os = "macos")]
        {
            let _ = window;
            self.menu.remove_for_nsapp();
        }
        #[cfg(windows)]
        if let Some(handle) = handle(window) {
            // SAFETY: as when it was shown.
            unsafe { self.menu.remove_for_hwnd(handle) }.ok();
        }
    }
}

#[cfg(windows)]
fn handle(window: &dyn Window) -> Option<isize> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}
