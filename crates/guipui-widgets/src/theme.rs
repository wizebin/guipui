//! The colours and sizes that widgets take.

use guipui::component::Cx;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Preferences;

/// Give one to the root with `.provide(theme)`. Any of it can be changed: `Theme { accent: mine, ..Theme::DARK }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub background: Color,
    pub surface: Color,
    /// What stands out from a `surface`, such as a button or a heading row.
    pub raised: Color,
    /// Borders and dividers.
    pub line: Color,
    pub text: Color,
    /// Words that matter less.
    pub muted: Color,
    pub accent: Color,
    /// Words on the `accent`.
    pub on_accent: Color,
    pub danger: Color,
    pub focus: Color,
    pub radius: f32,
    pub text_size: f32,
    /// How tall buttons and fields are.
    pub control: f32,
    /// How many seconds a control takes to change its look.
    pub ease: f32,
    /// The most a dialog takes across.
    pub dialog_width: f32,
}

const LIGHT_SERIES: [Color; 6] = [
    Color::hex(0x25_7de0),
    Color::hex(0xf4_7230),
    Color::hex(0x00_b894),
    Color::hex(0xf2_a600),
    Color::hex(0xee_7fac),
    Color::hex(0x00_8a17),
];
const DARK_SERIES: [Color; 6] = [
    Color::hex(0x33_8ced),
    Color::hex(0xe7_6624),
    Color::hex(0x00_a888),
    Color::hex(0xd2_8e05),
    Color::hex(0xe2_4d8b),
    Color::hex(0x0a_ac23),
];

impl Theme {
    /// Colours for the lines and bars of a chart, by their order, that people who don't see all colours can tell apart. There
    /// are six, and any more are all muted.
    pub fn series(&self, place: usize) -> Color {
        let hues = if self.is_dark() { &DARK_SERIES } else { &LIGHT_SERIES };
        hues.get(place).copied().unwrap_or(self.muted)
    }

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
        raised: Color::hex(0xfa_fbfd),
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

    /// With more contrast, for when the system asks for that.
    pub fn sharper(&self) -> Theme {
        Theme { line: self.line.mix(self.text, 0.5), muted: self.muted.mix(self.text, 0.6), ..*self }
    }

    pub fn is_dark(&self) -> bool {
        brightness(self.surface) < 0.25
    }

    /// A fill and an edge, with the theme's corners.
    pub fn boxed(&self, fill: Color, edge: Color) -> Paint {
        Paint {
            background: Some(fill),
            border: Some(Border { width: 1.0, colors: Sides::all(edge) }),
            radius: self.radius,
            color: Some(self.text),
            ..Paint::default()
        }
    }

    /// With room for the ring that `focused` draws, so that nothing moves when it comes.
    pub fn ready(&self, radius: f32) -> Paint {
        let clear = Border { width: 2.0, colors: Sides::all(self.focus.with_alpha(0.0)) };
        Paint { border: Some(clear), radius, ..Paint::default() }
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

/// How bright it looks, from 0 to 1.
pub fn brightness(color: Color) -> f32 {
    let [red, green, blue, _] = color.with_alpha(1.0).linear_premultiplied();
    red * 0.2126 + green * 0.7152 + blue * 0.0722
}

/// White or nearly black, whichever is easier to read on this.
pub fn ink_on(fill: Color) -> Color {
    let light = brightness(fill);
    if 1.05 / (light + 0.05) >= (light + 0.05) / 0.06 { Color::WHITE } else { Color::hex(0x11_1318) }
}

/// What a badge, a notice or an icon means by its colour. Say it in words too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tint {
    #[default]
    Neutral,
    Info,
    Good,
    Warning,
    Bad,
}

impl Tint {
    pub fn color(self, theme: &Theme) -> Color {
        let dark = theme.is_dark();
        match self {
            Tint::Neutral => theme.muted,
            Tint::Info => theme.accent,
            Tint::Good if dark => Color::hex(0x3c_cb7f),
            Tint::Good => Color::hex(0x0a_7a3b),
            Tint::Warning if dark => Color::hex(0xfb_b315),
            Tint::Warning => Color::hex(0x9a_5b00),
            Tint::Bad if dark => Color::hex(0xff_8080),
            Tint::Bad => Color::hex(0xc0_2323),
        }
    }
}
