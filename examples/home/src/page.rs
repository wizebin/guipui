use std::sync::LazyLock;

use guipui::VERSION;
use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::{Element, column, row, scroll, spacer, stack, text, tiles, wrap};
use guipui::geometry::Point;
use guipui::paint::{Color, Paint, Transform};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button, field, slider, switch};
use guipui_widgets::theme::{Theme, theme};

use crate::Msg;
use crate::counter::{CounterProps, counter};
use crate::kit::backdrop::{Flow, Palette, backdrop};
use crate::kit::code::{CodeViewProps, code_view};
use crate::kit::cube::{CubeProps, Spin, cube, facing};
use crate::logo::{BLUE, PINK, logo};

pub const SITE: &str = "https://guipui.com";
const SOURCE: &str = "https://github.com/wizebin/guipui";
const NARROW: f32 = 820.0;
const WIDEST: f32 = 1060.0;

const COUNTER: &str = include_str!("counter.rs");
static INSTALL: LazyLock<String> = LazyLock::new(|| {
    let crates = "guipui guipui-macros guipui-widgets guipui-window";
    format!("cargo new hello\ncd hello\ncargo add --git {SOURCE} --tag v{VERSION} {crates}")
});

struct Example {
    title: &'static str,
    about: &'static str,
    host: &'static str,
}

const EXAMPLES: [Example; 6] = [
    Example {
        title: "Kitchen sink",
        about: "See all of our core components and how to build your own.",
        host: "kitchensink",
    },
    Example {
        title: "SVG editor",
        about: "Draw, or let an AI draw with you. We built our logo with this.",
        host: "svgeditor",
    },
    Example { title: "Animator", about: "Onion skin simple animations.", host: "animator" },
    Example {
        title: "Byte explorer",
        about: "Open a file of any size, see its bytes in many formats, highlight and edit them.",
        host: "byteexplorer",
    },
    Example {
        title: "Disk space",
        about: "A tree view of what's taking up space on your hard drive.",
        host: "diskspace",
    },
    Example {
        title: "Screenshot",
        about: "A tray app that takes screenshots of your desktop. On the web this just shows a sample.",
        host: "screenshot",
    },
];

fn go(place: &str) -> Msg {
    Msg::Visit(format!("{SITE}{place}"))
}

fn link(theme: &Theme, key: &str, label: &str, tone: Tone, to: Msg) -> Element<Msg> {
    button(theme, label, tone).key(key).height(42).role(Role::Link).on_press(to)
}

fn hero(theme: &Theme, narrow: bool) -> Element<Msg> {
    let size = if narrow { 38.0 } else { 52.0 };
    let title = text("Rust User Interfaces for Fun and Profit.").font_size(size).weight(700).color(theme.text);
    let line = |words: &str| text(words).font_size(18).color(second(theme));
    column()
        .gap(18)
        .expand(1)
        .justify(Justify::Center)
        .child(title.role(Role::Heading).level(1))
        .child(line("Write your code once, run natively on macOS, Linux, and Windows or run directly in the browser. This page was built with GuiPui!"))
        .child(line("Make full desktop apps, full websites, embed it in your Rust games. Do what you want, it's free, ergonomic, and fast."))
        .child(
            wrap()
                .gap(10)
                .child(link(theme, "kitchen", "See everything it does", Tone::Primary, open("kitchensink")))
                .child(link(theme, "docs", "Rust docs", Tone::Plain, go("/docs/")))
                .child(link(theme, "llms", "Docs for LLMs", Tone::Plain, go("/llms/")))
                .child(link(theme, "source", "GitHub", Tone::Plain, Msg::Visit(SOURCE.to_owned()))),
        )
}

fn open(host: &str) -> Msg {
    Msg::Visit(format!("https://{host}.guipui.com"))
}

fn side(theme: &Theme, title: &str) -> Element<Msg> {
    let title = text(title).font_size(theme.text_size + 3.0).color(theme.text);
    column().pad(16).gap(14).align(Align::Center).justify(Justify::Center).child(title)
}

#[component]
fn play(cx: &mut Cx, size: f32) -> Element<Msg> {
    let theme = theme(cx);
    let spin = cx.state("spin", || Spin::new(facing(0)));
    let presses = cx.state("presses", || 0);
    let loud = cx.state("loud", || 0.4_f32);
    let name = cx.state("name", String::new);
    let lamp = cx.state("lamp", || true);
    let greeting =
        if name.get().is_empty() { "What's your name?".to_owned() } else { format!("Hello, {}!", name.get()) };
    let press = button(&theme, format!("Pressed {}", presses.get()), Tone::Primary);
    let write = name.setter();
    let named = field(&theme, name.get()).key("name").label("Your name").width(Length::Fill(1.0));
    let volume = slider(&theme, *loud.get(), loud.setter()).key("volume").label("Volume");
    let turn = |to: usize| spin.update(move |spin| spin.send(facing(to)));
    let sides = vec![
        side(&theme, "Drag me around")
            .child(press.key("press").on_press(presses.update(|presses| *presses += 1)))
            .child(button(&theme, "Turn me", Tone::Quiet).key("turn").on_press(turn(1))),
        side(&theme, &format!("Volume {:.0}%", loud.get() * 100.0))
            .child(volume)
            .child(button(&theme, "And again", Tone::Quiet).key("again").on_press(turn(2))),
        side(&theme, &greeting)
            .child(named.on_change(move |typed| write.set(typed.to_owned())))
            .child(button(&theme, "Once more", Tone::Quiet).key("more").on_press(turn(3))),
        side(&theme, if *lamp.get() { "The lamp is on" } else { "It's dark in here" })
            .child(switch(&theme, *lamp.get(), "Lamp").key("lamp").on_press(lamp.toggle()))
            .child(button(&theme, "Back to the front", Tone::Quiet).key("front").on_press(turn(0))),
        side(&theme, "This side up"),
        side(&theme, "You found the bottom"),
    ];
    let paint = theme.boxed(theme.surface.with_alpha(1.0), theme.line);
    let spin = spin.get().clone();
    cube(CubeProps { name: "cube", size, spin, paint, children: sides })
}

fn card(theme: &Theme, example: &Example) -> Element<Msg> {
    let lit = theme.accent;
    let theme = *theme;
    column()
        .key(example.host)
        .pad(18)
        .gap(6)
        .paint(Paint { radius: 12.0, ..theme.boxed(theme.surface.with_alpha(0.82), theme.line) })
        .hovered(move |paint| Paint { background: Some(theme.surface.mix(lit, 0.16)), ..paint })
        .focused(move |paint| theme.focused(paint))
        .transition(theme.ease)
        .motion(|input| {
            let up = if input.hovered && !input.less_motion { -2.0 } else { 0.0 };
            Transform { translate: Point::new(0.0, up), ..Transform::default() }.settled()
        })
        .cursor(Cursor::Pointer)
        .role(Role::Link)
        .label(format!("{}: {}", example.title, example.about))
        .on_press(open(example.host))
        .child(text(example.title).font_size(17).weight(600).color(theme.text))
        .child(text(example.about).font_size(14).color(second(&theme)))
}

fn heading(theme: &Theme, words: &str) -> Element<Msg> {
    text(words).font_size(22).weight(700).color(theme.text).role(Role::Heading).level(2)
}

fn small_print(theme: &Theme) -> Element<Msg> {
    let line = |words: &str| text(words).font_size(14).color(second(theme));
    column()
        .gap(6)
        .pad(18)
        .paint(Paint { radius: 12.0, ..theme.boxed(theme.surface.with_alpha(0.82), theme.line) })
        .child(heading(theme, "Small print"))
        .child(line("guipui is free and MIT licensed, provided as-is, you accept all responsibility for its use and we take absolutely none."))
        .child(line("We will not support you, any version may suddenly break without any notice. Fork it if you need it to be consistent."))
}

fn colors(theme: &Theme) -> Palette {
    Palette([theme.background, theme.background.mix(BLUE, 0.32), theme.background.mix(PINK, 0.24)])
}

/// Grey enough to come second, and dark enough to be read over the backdrop.
fn second(theme: &Theme) -> Color {
    theme.muted.mix(theme.text, 0.45)
}

#[component]
pub fn page(cx: &mut Cx, flow: Flow) -> Element<Msg> {
    let theme = theme(cx);
    let screen = cx.screen();
    let narrow = screen.width < NARROW;
    let top = row()
        .gap(12)
        .align(Align::Center)
        .child(logo(44.0))
        .child(text("guipui").font_size(22).weight(700).color(theme.text))
        .child(spacer())
        .child(
            (!narrow).then(|| text("good user interface, proper user interface").font_size(13).color(second(&theme))),
        );
    let cube = row().justify(Justify::Center).child(play(PlayProps { size: if narrow { 180.0 } else { 220.0 } }));
    let hero = hero(&theme, narrow);
    let first = if narrow {
        column().gap(20).child(hero).child(cube)
    } else {
        row().gap(24).align(Align::Center).child(hero).child(cube)
    };
    let shown = COUNTER.find("#[component]").map_or(COUNTER, |start| &COUNTER[start..]);
    let written = code_view(CodeViewProps {
        name: "counter",
        title: "A counter".to_owned(),
        source: shown,
        ..CodeViewProps::default()
    });
    let install = code_view(CodeViewProps {
        name: "install",
        title: "In a terminal".to_owned(),
        source: INSTALL.as_str(),
        plain: true,
        ..CodeViewProps::default()
    });
    let needs = text("It isn't on crates.io yet, so cargo gets it from GitHub. You'll need Rust 1.92 or later, and on Linux the libudev headers.")
        .color(second(&theme));
    let running = row()
        .gap(12)
        .align(Align::Center)
        .child(text("And here it is:").color(second(&theme)))
        .child(counter(CounterProps {}));
    let content = column()
        .width(Length::Fill(1.0))
        .max_width(WIDEST)
        .gap(if narrow { 28 } else { 36 })
        .child(top)
        .child(first)
        .child(heading(&theme, "Things made with it"))
        .child(tiles(260).gap(14).children(EXAMPLES.iter().map(|example| card(&theme, example))))
        .child(heading(&theme, "Install it"))
        .child(column().gap(14).child(install).child(needs))
        .child(heading(&theme, "Quick developer preview"))
        .child(column().gap(14).child(written).child(running))
        .child(small_print(&theme));
    stack()
        .fill()
        .background(theme.background)
        .child(backdrop(&flow, colors(&theme)))
        .child(scroll().key("page").fill().align(Align::Center).pad_xy(if narrow { 18 } else { 32 }, 28).child(content))
}
