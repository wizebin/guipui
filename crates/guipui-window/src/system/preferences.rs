//! What the system is set to. Read again as a window gets the focus, since settings are changed elsewhere.

use guipui::platform::Preferences;
#[cfg(any(target_os = "macos", windows))]
use winit::window::{Theme, Window};

#[cfg(target_os = "macos")]
pub fn preferences(window: &Window) -> Preferences {
    crate::system::macos::preferences(window.theme().map(|theme| theme == Theme::Dark))
}

#[cfg(windows)]
pub fn preferences(window: &Window) -> Preferences {
    windows::preferences(window.theme().map(|theme| theme == Theme::Dark))
}

#[cfg(target_arch = "wasm32")]
pub fn preferences(_window: &winit::window::Window) -> Preferences {
    crate::web::preferences()
}

#[cfg(target_os = "linux")]
pub fn preferences(_window: &winit::window::Window) -> Preferences {
    crate::system::portal::preferences()
}

#[cfg(target_os = "ios")]
pub fn preferences(window: &winit::window::Window) -> Preferences {
    crate::phone::ios::preferences(window)
}

#[cfg(target_os = "android")]
pub fn preferences(window: &winit::window::Window) -> Preferences {
    crate::phone::android::preferences(window)
}

#[cfg(windows)]
mod windows {
    use std::ptr::{from_mut, null_mut};
    use std::time::Duration;

    use guipui::platform::Preferences;
    use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SystemParametersInfoW,
    };

    pub fn preferences(dark: Option<bool>) -> Preferences {
        let mut animates: i32 = 1;
        let size = size_of::<HIGHCONTRASTW>() as u32;
        let mut contrast = HIGHCONTRASTW { cbSize: size, dwFlags: 0, lpszDefaultScheme: null_mut() };
        // SAFETY: each is given a place of the kind and size it writes.
        let (moves, sharp) = unsafe {
            (
                SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, from_mut(&mut animates).cast(), 0) != 0,
                SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, from_mut(&mut contrast).cast(), 0) != 0,
            )
        };
        Preferences {
            dark,
            less_motion: moves && animates == 0,
            more_contrast: sharp && contrast.dwFlags & HCF_HIGHCONTRASTON != 0,
            // SAFETY: it only asks.
            double_click: Some(Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }))),
        }
    }
}
