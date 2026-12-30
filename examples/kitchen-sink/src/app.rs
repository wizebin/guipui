use guipui::file::File;
use guipui::keymap::Keymap;
use guipui::paint::Color;
use guipui::platform::Preferences;
use guipui_widgets::theme::{Theme, ink_on};
use guipui_window::Buzz;
use guipui_window::pad::Pad;

use crate::gallery;
use crate::kit::backdrop::Flow;
use crate::kit::creature::Creature;
use crate::kit::world::World;

pub const SEARCH: &str = "search";
const SMALLEST_TEXT: f32 = 11.0;
const LARGEST_TEXT: f32 = 18.0;
const ROUNDEST: f32 = 20.0;

const DUSK: Theme = Theme {
    background: Color::hex(0x1d_1726),
    surface: Color::hex(0x28_2034),
    raised: Color::hex(0x33_2a42),
    line: Color::hex(0x4a_3d5e),
    text: Color::hex(0xf5_ecf7),
    muted: Color::hex(0xb3_a3c2),
    accent: Color::hex(0xff_9f6b),
    on_accent: Color::hex(0x11_1318),
    danger: Color::hex(0xd6_3b5c),
    focus: Color::hex(0xff_d2b0),
    radius: 11.0,
    ..Theme::DARK
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Rsx,
    Builders,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Demo,
    Component,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Dark,
    Light,
    Custom,
}

impl Preset {
    pub const NAMES: [&str; 3] = ["Dark", "Light", "Custom"];

    pub fn of(theme: &Theme) -> Preset {
        match theme {
            theme if [Theme::DARK, Theme::DARK.sharper()].contains(theme) => Preset::Dark,
            theme if [Theme::LIGHT, Theme::LIGHT.sharper()].contains(theme) => Preset::Light,
            _ => Preset::Custom,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swatch {
    Background,
    Surface,
    Raised,
    Line,
    Text,
    Muted,
    Accent,
    Danger,
    Focus,
}

impl Swatch {
    pub const ALL: [Swatch; 9] = [
        Swatch::Accent,
        Swatch::Background,
        Swatch::Surface,
        Swatch::Raised,
        Swatch::Line,
        Swatch::Text,
        Swatch::Muted,
        Swatch::Danger,
        Swatch::Focus,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Swatch::Background => "Background",
            Swatch::Surface => "Surface",
            Swatch::Raised => "Raised",
            Swatch::Line => "Line",
            Swatch::Text => "Text",
            Swatch::Muted => "Muted",
            Swatch::Accent => "Accent",
            Swatch::Danger => "Danger",
            Swatch::Focus => "Focus",
        }
    }

    pub fn of(self, theme: &Theme) -> Color {
        match self {
            Swatch::Background => theme.background,
            Swatch::Surface => theme.surface,
            Swatch::Raised => theme.raised,
            Swatch::Line => theme.line,
            Swatch::Text => theme.text,
            Swatch::Muted => theme.muted,
            Swatch::Accent => theme.accent,
            Swatch::Danger => theme.danger,
            Swatch::Focus => theme.focus,
        }
    }

    fn paint(self, theme: &mut Theme, color: Color) {
        match self {
            Swatch::Background => theme.background = color,
            Swatch::Surface => theme.surface = color,
            Swatch::Raised => theme.raised = color,
            Swatch::Line => theme.line = color,
            Swatch::Text => theme.text = color,
            Swatch::Muted => theme.muted = color,
            Swatch::Accent => (theme.accent, theme.on_accent) = (color, ink_on(color)),
            Swatch::Danger => theme.danger = color,
            Swatch::Focus => theme.focus = color,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Given {
    pub files: Vec<File>,
    pub saved: Option<String>,
}

pub fn told_size(file: &File) -> String {
    match file.size() {
        Some(size) if size < 1000 => format!("{size} bytes"),
        Some(size) if size < 1_000_000 => format!("{:.1} kB", size as f64 / 1e3),
        Some(size) => format!("{:.1} MB", size as f64 / 1e6),
        None => "a folder".to_owned(),
    }
}

impl Given {
    pub fn listed(&self) -> String {
        self.files.iter().map(|file| format!("{}, {}\n", file.name(), told_size(file))).collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pads {
    pub connected: Vec<Pad>,
    pub kept: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tube(pub bool);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Behind(pub bool);

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Home,
    Open(&'static str),
    Search(String),
    OpenFirst,
    FocusSearch,
    Written(Style),
    Show(Source),
    Theme(Preset),
    Preferences(Preferences),
    Paint(Swatch, Color),
    Round(f32),
    TextSize(f32),
    Give(Vec<File>),
    Saved(String),
    Pads(Vec<Pad>),
    KeepPads(bool),
    Tube(bool),
    Behind(bool),
    Remap(Keymap),
    Drawer(bool),
    ChooseFiles,
    SaveList,
    Profile,
    Front,
    Note(f32),
    Buzz(Buzz),
    Quit,
}

impl Msg {
    pub fn preset(place: usize) -> Msg {
        Msg::Theme([Preset::Dark, Preset::Light, Preset::Custom][place.min(2)])
    }
}

#[derive(Clone, PartialEq)]
pub struct App {
    pub open: Option<&'static str>,
    pub search: String,
    pub style: Style,
    pub source: Source,
    pub theme: Theme,
    pub given: Given,
    pub pads: Pads,
    pub tube: Tube,
    pub behind: Behind,
    pub flow: Flow,
    pub creature: Creature,
    pub world: World,
    pub keymap: Keymap,
    pub drawer: bool,
    follows: bool,
    custom: Theme,
}

impl Default for App {
    fn default() -> App {
        App {
            open: None,
            search: String::new(),
            style: Style::Rsx,
            source: Source::Demo,
            theme: Theme::DARK,
            given: Given::default(),
            pads: Pads::default(),
            tube: Tube::default(),
            behind: Behind::default(),
            flow: Flow::default(),
            creature: Creature::default(),
            world: World::default(),
            keymap: Keymap::default(),
            drawer: false,
            follows: true,
            custom: DUSK,
        }
    }
}

impl App {
    pub fn update(&mut self, message: Msg) {
        self.follows &= !matches!(message, Msg::Theme(_) | Msg::Paint(..) | Msg::Round(_) | Msg::TextSize(_));
        match message {
            Msg::Home => (self.open, self.pads.kept, self.drawer) = (None, false, false),
            Msg::Open(id) => self.show(id),
            Msg::Search(text) => self.search = text,
            Msg::OpenFirst => {
                if let Some(entry) = gallery::matching(&self.search).first() {
                    self.show(entry.id);
                }
            }
            Msg::Give(files) => self.given = Given { files, saved: None },
            Msg::Pads(connected) => self.pads.connected = connected,
            Msg::KeepPads(kept) => self.pads.kept = kept,
            Msg::Remap(keymap) => self.keymap = keymap,
            Msg::Drawer(open) => self.drawer = open,
            Msg::Tube(on) => self.tube = Tube(on),
            Msg::Behind(on) => self.behind = Behind(on),
            Msg::Saved(words) => self.given.saved = Some(words),
            // In a narrow window the search is in the drawer.
            Msg::FocusSearch => self.drawer = true,
            Msg::ChooseFiles | Msg::SaveList | Msg::Profile | Msg::Front | Msg::Quit => {}
            Msg::Note(_) | Msg::Buzz(_) => {}
            Msg::Written(style) => (self.style, self.source) = (style, Source::Demo),
            Msg::Show(source) => self.source = source,
            Msg::Preferences(preferences) if self.follows => self.theme = Theme::of(&preferences),
            Msg::Preferences(_) => {}
            Msg::Theme(Preset::Dark) => self.theme = Theme::DARK,
            Msg::Theme(Preset::Light) => self.theme = Theme::LIGHT,
            Msg::Theme(Preset::Custom) => self.theme = self.custom,
            Msg::Paint(swatch, color) => self.edit(|theme| swatch.paint(theme, color)),
            Msg::Round(radius) => self.edit(|theme| theme.radius = radius.round().clamp(0.0, ROUNDEST)),
            Msg::TextSize(size) => {
                self.edit(|theme| theme.text_size = size.round().clamp(SMALLEST_TEXT, LARGEST_TEXT));
            }
        }
    }

    fn show(&mut self, id: &'static str) {
        (self.open, self.source, self.pads.kept, self.drawer) = (Some(id), Source::Demo, false, false);
    }

    fn edit(&mut self, change: impl FnOnce(&mut Theme)) {
        change(&mut self.theme);
        self.custom = self.theme;
    }
}
