use guipui::component::Cx;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Preferences;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub background: Color,
    pub surface: Color,
    pub raised: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub danger: Color,
    pub focus: Color,
    pub radius: f32,
    pub text_size: f32,
    pub control: f32,
    pub ease: f32,
    pub dialog_width: f32,
}

impl Theme {
    pub const DARK: Theme = Theme {
        background: Color::hex(0x0f_1420),
        surface: Color::hex(0x16_1d2e),
        raised: Color::hex(0x1e_2740),
        line: Color::hex(0x2e_3958),
        text: Color::hex(0xe6_eaf2),
        muted: Color::hex(0x8a_94ab),
        accent: Color::hex(0x3b_82f6),
        on_accent: Color::WHITE,
        danger: Color::hex(0xef_4444),
        focus: Color::hex(0x93_c5fd),
        radius: 6.0,
        text_size: 14.0,
        control: 34.0,
        ease: 0.12,
        dialog_width: 420.0,
    };

    pub const LIGHT: Theme = Theme {
        background: Color::hex(0xf4_f5f7),
        surface: Color::WHITE,
        raised: Color::WHITE,
        line: Color::hex(0xd5_d9e2),
        text: Color::hex(0x1a_2030),
        muted: Color::hex(0x67_7087),
        accent: Color::hex(0x25_63eb),
        on_accent: Color::WHITE,
        danger: Color::hex(0xdc_2626),
        focus: Color::hex(0x25_63eb),
        radius: 6.0,
        text_size: 14.0,
        control: 34.0,
        ease: 0.12,
        dialog_width: 420.0,
    };

    /// Dark or light as the system is, and sharper if it asks for more contrast. Dark where the system doesn't say.
    pub fn of(preferences: &Preferences) -> Theme {
        let theme = if preferences.dark.unwrap_or(true) { Theme::DARK } else { Theme::LIGHT };
        if preferences.more_contrast { theme.sharper() } else { theme }
    }

    pub fn sharper(&self) -> Theme {
        Theme { line: self.line.mix(self.text, 0.5), muted: self.muted.mix(self.text, 0.6), ..*self }
    }

    pub fn is_dark(&self) -> bool {
        let [red, green, blue, _] = self.surface.with_alpha(1.0).linear_premultiplied();
        red * 0.2126 + green * 0.7152 + blue * 0.0722 < 0.25
    }

    pub fn boxed(&self, fill: Color, edge: Color) -> Paint {
        Paint {
            background: Some(fill),
            border: Some(Border { width: 1.0, colors: Sides::all(edge) }),
            radius: self.radius,
            color: Some(self.text),
            ..Paint::default()
        }
    }

    pub fn focused(&self, paint: Paint) -> Paint {
        Paint { border: Some(Border { width: 2.0, colors: Sides::all(self.focus) }), ..paint }
    }
}

/// The one provided, or else one that follows the system.
pub fn theme(cx: &mut Cx) -> Theme {
    let provided = cx.context::<Theme>();
    provided.map_or_else(|| Theme::of(&cx.preferences()), |theme| *theme)
}
