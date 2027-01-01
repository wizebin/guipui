//! Interfaces made at random, for what nobody thought to test. `GUIPUI_SEEDS=20000` tries more of them, and
//! `GUIPUI_FIRST_SEED` starts further on.

#[path = "bent/pipe.rs"]
mod pipe;

use std::env;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use guipui::component::{Cx, component};
use guipui::element::{
    Code, Element, column, grid, hscroll, input, list, native, panel, picture, row, scroll, stack, text, tiles,
    uneven_list, wrap,
};
use guipui::event::{Direction, Event, Key, Modifiers, PointerButton, PointerId, PointerKind};
use guipui::geometry::{Point, Rect, Size};
use guipui::native::Natives;
use guipui::paint::panel::Panel;
use guipui::paint::picture::{Picture, Shows};
use guipui::paint::projection::Projection;
use guipui::paint::{Color, Outline, Paint, Transform};
use guipui::style::{Align, Float, Justify, Length};
use guipui::text::fonts::Fonts;
use guipui::tracks::Tracks;
use guipui::ui::Ui;

use pipe::Pipe;

const WORDS: [&str; 8] =
    ["", "one", "one two three four five", "héllo 👨‍👩‍👧 wörld", "שלום עולם abc", "a\nb\n\nc", "\n", "e\u{301}\u{301} x"];
const KEYS: [Key; 14] = [
    Key::Backspace,
    Key::Delete,
    Key::Enter,
    Key::Tab,
    Key::Escape,
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::Home,
    Key::End,
    Key::PageUp,
    Key::PageDown,
    Key::Space,
];

/// A field that no component keeps the text of, as what's typed there would be the difference.
const STILL: usize = 203;
/// Lists and grids, which make the same thing for many rows.
const BUILDS: Range<usize> = 11..14;
/// Of the looks that ask for the focus.
const AUTOFOCUS: Range<usize> = 44..47;

/// Numbers that are the same every time, so what fails can be tried again.
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn odds(&mut self, of: usize) -> bool {
        self.below(of) == 0
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Spec {
    kind: usize,
    key: Option<usize>,
    word: usize,
    looks: [usize; 9],
    inside: Vec<Spec>,
}

fn spec(dice: &mut Dice, depth: usize, unique: &mut usize, repeats: bool) -> Spec {
    let kind = if depth == 0 { dice.below(3) } else { dice.below(18) };
    let count = if depth == 0 || kind < 3 { 0 } else { dice.below(5) };
    *unique += 1;
    let named = *unique;
    let key = (!dice.odds(3)).then(|| if repeats { dice.below(9) } else { named });
    Spec {
        kind,
        key,
        word: dice.below(WORDS.len()),
        looks: std::array::from_fn(|_| dice.below(100)),
        inside: (0..count)
            .map(|_| {
                let inner = spec(dice, depth - 1, unique, repeats);
                if repeats || !BUILDS.contains(&kind) { inner } else { bare(inner) }
            })
            .collect(),
    }
}

fn bare(spec: Spec) -> Spec {
    Spec { key: None, inside: spec.inside.into_iter().map(bare).collect(), ..spec }
}

fn change(dice: &mut Dice, spec: &mut Spec, repeats: bool, unique: &mut usize) {
    match dice.below(8) {
        0 => spec.word = dice.below(WORDS.len()),
        1 => {
            let at = dice.below(9);
            spec.looks[at] = dice.below(100);
        }
        2 if !spec.inside.is_empty() => drop(spec.inside.remove(dice.below(spec.inside.len()))),
        3 if spec.inside.len() > 1 => {
            let (one, other) = (dice.below(spec.inside.len()), dice.below(spec.inside.len()));
            spec.inside.swap(one, other);
        }
        4 if spec.kind > 2 => {
            let place = dice.below(spec.inside.len() + 1);
            let new = self::spec(dice, 1, unique, repeats);
            spec.inside.insert(place, if repeats { new } else { bare(new) });
        }
        _ if !spec.inside.is_empty() => {
            let at = dice.below(spec.inside.len());
            change(dice, &mut spec.inside[at], repeats, unique);
        }
        _ => spec.word = dice.below(WORDS.len()),
    }
}

fn length(look: usize) -> Option<Length> {
    Some(match look {
        0..50 => return None,
        50..65 => Length::Px(look as f32),
        65..70 => Length::Px(0.0),
        70..80 => Length::Fill(1.0),
        80..90 => Length::Parent(0.5),
        90..95 => Length::Screen(0.3),
        _ => Length::Fit,
    })
}

fn wrapped(cx: &mut Cx, spec: &Spec) -> Element<()> {
    let _ = cx.state("known", || 1);
    column().children(spec.inside.iter().map(made))
}

struct Told(usize);

impl PartialEq for Told {
    fn eq(&self, other: &Told) -> bool {
        self.0 == other.0
    }
}

fn told(cx: &mut Cx, _: &()) -> Element<()> {
    let told = cx.context::<Told>().map_or(0, |told| told.0);
    text(WORDS[told % WORDS.len()])
}

fn counted(cx: &mut Cx, spec: &Spec) -> Element<()> {
    let count = cx.state("count", || 0);
    let next = count.setter();
    let reached = *count.get();
    let limit = spec.looks[1] % 3;
    cx.effect("count", (reached, limit), move |effects| {
        // Down as well as up, or what it's at would depend on what it was.
        if reached != limit {
            effects.apply(next.set(if reached < limit { reached + 1 } else { limit }));
        }
    });
    row()
        .on_press(count.set(reached + 1))
        .children((0..reached % 4).map(|place| text(WORDS[place + 1])))
        .children(spec.inside.iter().map(made))
}

fn sized(cx: &mut Cx, spec: &Spec) -> Element<()> {
    let (place, size) = cx.measured("size");
    let within = column().children(spec.inside.iter().map(made)).child(text(format!("{}", size.width)));
    column().width(Length::Fill(1.0)).height(30).place_in(&place).child(within.absolute())
}

fn typed(cx: &mut Cx, spec: &Spec) -> Element<()> {
    let start = WORDS[spec.word];
    let words = cx.state("words", || start.to_owned());
    let write = words.setter();
    let field = input(words.get()).on_change(move |text| write.set(text.to_owned()));
    match spec.looks[8] % 4 {
        0 => field.multiline(),
        1 => field.code(Code::default()),
        2 => field.password(),
        _ => field,
    }
}

fn stilled(spec: &Spec) -> Spec {
    let mut looks = spec.looks;
    looks[8] = STILL;
    // A dialog scrolls to what asks for the focus as it opens, and not to what's added to it later.
    if AUTOFOCUS.contains(&looks[7]) {
        looks[7] = 60;
    }
    if BUILDS.contains(&spec.kind) {
        (looks[2], looks[3]) = (60, 60);
    }
    Spec { looks, inside: spec.inside.iter().map(stilled).collect(), ..spec.clone() }
}

fn made(spec: &Spec) -> Element<()> {
    let looks = spec.looks;
    let inside = || spec.inside.iter().map(made);
    let mut element = match spec.kind {
        0 => text(WORDS[spec.word]),
        1 if looks[8] == STILL => input(WORDS[spec.word]),
        1 => component(typed, spec.clone()),
        2 => text(WORDS[spec.word]).truncate(),
        4 if spec.word == 7 => native("web", "").children(inside()),
        3 | 4 => column().children(inside()),
        5 | 6 => row().children(inside()),
        7 => stack().children(inside()),
        8 => match looks[0] % 3 {
            0 => wrap().children(inside()),
            1 => tiles(40 + looks[1] % 3 * 20).children(inside()),
            _ => hscroll().children(inside()),
        },
        9 => scroll().children(inside()),
        10 => component(wrapped, spec.clone()),
        14 => column().provide(Told(spec.word)).children(inside()).child(component(told, ())),
        15 => component(counted, spec.clone()),
        16 => component(sized, spec.clone()),
        17 => {
            let turn = looks[1] as f32 / 100.0;
            column()
                .motion(move |input| Transform { rotate: input.age * turn, ..Transform::default() })
                .children(inside())
        }
        12 => {
            let rows = spec.clone();
            uneven_list(spec.inside.len() * 7, 10 + looks[0] % 30, move |place| {
                made(&rows.inside[place % rows.inside.len()]).key(format!("row {:?} {place}", rows.looks))
            })
        }
        13 => {
            let cells = spec.clone();
            let columns = Tracks::uniform(if spec.inside.is_empty() { 0 } else { 9 }, (30 + looks[1] % 40) as f32);
            grid(Tracks::uniform(spec.inside.len() * 7, (10 + looks[0] % 30) as f32), columns, move |row, column| {
                let inner = made(&cells.inside[(row + column) % cells.inside.len()]);
                inner.key(format!("cell {:?} {row} {column}", cells.looks))
            })
            .pin(looks[6] % 2, looks[8] % 2)
        }
        _ => {
            let rows = spec.clone();
            list(spec.inside.len() * 7, 10 + looks[0] % 30, move |place| {
                made(&rows.inside[place % rows.inside.len()]).key(format!("row {:?} {place}", rows.looks))
            })
        }
    };
    if let Some(key) = spec.key {
        element = element.key(format!("key {key}"));
    }
    if matches!(spec.kind, 10 | 15 | 16) {
        return element;
    }
    if let Some(width) = length(looks[2]) {
        element = element.width(width);
    }
    if let Some(height) = length(looks[3]) {
        element = element.height(height);
    }
    if looks[4] < 20 {
        element = element.expand(looks[4] % 3);
    }
    if looks[4] > 90 {
        element = element.shrink(looks[4] % 2);
    }
    if looks[5] < 20 {
        element = element.pad(looks[5] % 9).gap(looks[5] % 5);
    }
    if looks[5] > 80 {
        element = element.margin(looks[5] % 9);
    }
    element = element.align([Align::Start, Align::Center, Align::End, Align::Stretch][looks[6] % 4]);
    element = element.justify([Justify::Start, Justify::Center, Justify::End, Justify::SpaceBetween][looks[6] / 25]);
    let ink = Color::srgb(looks[0] as f32 / 100.0, looks[1] as f32 / 100.0, 0.5);
    element = match looks[1] {
        0..30 => element.background(ink),
        30..36 => element.background(ink).radius(6).clip(),
        36..42 => element.outline(looks[0] % 9, ink),
        42..48 => element.background(ink).focused(move |paint| Paint { outline: Some(ring(ink)), ..paint }),
        48..54 => {
            element.background(ink).hovered(move |paint| Paint { outline: Some(ring(ink)), ..paint }).transition(0.3)
        }
        54..58 => element.background(ink).opacity(0.5),
        58..62 => element.cull(),
        _ => element,
    };
    element = match looks[8] {
        0..6 => element.on_layout(|_| ()),
        6..12 => element.on_appear(0.1, ()),
        12..18 => element.on_key_change(|_| ()),
        18..24 => element.on_scrolled(|_| ()),
        24..32 => element.drag_item("item"),
        _ => element,
    };
    match looks[7] {
        0..4 => element.absolute(),
        4..8 => element.float(Float::below()),
        8..12 => element.aspect(1.5),
        12..16 => element.max_width(40),
        16..20 => element.min_height(30),
        20..40 => element.on_press(()),
        40..44 => element.selectable(),
        look if AUTOFOCUS.contains(&look) => element.autofocus(),
        47..50 => element.focus_scope(),
        50..54 => element.put_away(true),
        _ => element,
    }
}

fn ring(color: Color) -> Outline {
    Outline { color, width: 3.0, gap: 8.0 }
}

/// Uneven lists are to be told how tall to be. In the rows of another, or in what has a shape to
/// keep, they go round in circles.
fn told_heights(mut spec: Spec, around: bool) -> Spec {
    let (uneven, shaped) = (spec.kind == 12, (8..12).contains(&spec.looks[7]));
    if uneven && (around || shaped) {
        (spec.looks[3], spec.looks[7]) = (50 + spec.looks[3] % 15, 60);
    }
    let around = around || uneven || shaped;
    spec.inside = spec.inside.into_iter().map(|inner| told_heights(inner, around)).collect();
    spec
}

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("fonts/Anton-Regular.ttf").to_vec());
    fonts
}

fn seeds(usual: u64) -> std::ops::Range<u64> {
    let told = |name: &str| env::var(name).ok().and_then(|told| told.parse().ok());
    let first = told("GUIPUI_FIRST_SEED").unwrap_or(1);
    first..first + told("GUIPUI_SEEDS").unwrap_or(usual)
}

/// Which of two with one key is which isn't promised, only what's shown.
fn rects(ui: &mut Ui<()>, repeats: bool) -> Vec<String> {
    let id = |id: u64| if repeats { 0 } else { id };
    let nodes = &ui.layout().nodes;
    nodes.iter().map(|node| format!("{} {:?} {:?}", id(node.id.0), node.rect, node.text())).collect()
}

fn page(dice: &mut Dice, unique: &mut usize, repeats: bool) -> Spec {
    Spec { kind: 3, ..spec(dice, 4, unique, repeats) }
}

/// Some of it on a panel, which a scene shows at a slant or round a pipe.
struct Room {
    screen: Panel,
    world: Picture,
}

impl Room {
    fn round() -> Room {
        let (screen, world) = (Panel::new(300, 200), Picture::new(()));
        world.set_shows([Shows::bent(&Picture::from(&screen), Arc::new(Pipe(0.1)))]);
        Room { screen, world }
    }

    fn new() -> Room {
        let (screen, world) = (Panel::new(300, 200), Picture::new(()));
        let place = Projection([0.7, 0.1, 0.1, 0.0, 0.8, 0.1, 0.1, 0.0, 1.0]);
        world.set_shows([Shows::flat(&Picture::from(&screen), place, Rect::new(0.0, 0.0, 1.0, 0.9))]);
        Room { screen, world }
    }

    fn made(&self, spec: &Spec) -> Element<()> {
        let (there, here) = spec.inside.split_at(spec.inside.len().div_ceil(2));
        let there = column().children(there.iter().map(made));
        let around = Spec { inside: here.to_vec(), ..spec.clone() };
        stack().fill().child(picture(&self.world).fill()).child(made(&around)).child(panel(&self.screen).child(there))
    }
}

fn kept_matches_fresh(repeats: bool, measure: Option<Fonts>) {
    for seed in seeds(400) {
        let (mut dice, mut unique) = (Dice::new(seed), 0);
        let mut now = page(&mut dice, &mut unique, repeats);
        let start = |spec: &Spec| {
            let ui = Ui::new(Size::new(300.0, 200.0), made(&stilled(spec)));
            match &measure {
                Some(fonts) => ui.with_measure(fonts.clone()),
                None => ui,
            }
        };
        let mut kept = start(&now);
        kept.layout();
        for step in 0..6 {
            let before = now.clone();
            change(&mut dice, &mut now, repeats, &mut unique);
            kept.set_root(made(&stilled(&now)));
            // It may hold a row more than that, one with the focus that's out of view.
            let shown = rects(&mut kept, repeats);
            let missing: Vec<String> =
                rects(&mut start(&now), repeats).into_iter().filter(|rect| !shown.contains(rect)).collect();
            assert!(missing.is_empty(), "seed {seed}, step {step}: {missing:?} from {before:?} to {now:?}");
        }
    }
}

#[test]
fn what_changed_is_laid_out_as_though_it_were_new() {
    kept_matches_fresh(false, None);
    kept_matches_fresh(false, Some(fonts()));
}

#[test]
fn so_is_what_repeats_a_key() {
    kept_matches_fresh(true, None);
}

fn happens(ui: &mut Ui<()>, dice: &mut Dice) {
    let position = Point::new(dice.below(320) as f32, dice.below(220) as f32);
    let pointer = PointerId(dice.below(3) as u64);
    let kind = if pointer == PointerId::MOUSE { PointerKind::Mouse } else { PointerKind::Touch };
    let event = match dice.below(18) {
        0..3 => Event::PointerDown { pointer, position, kind },
        3..6 => Event::PointerMove { pointer, position, kind },
        6 | 7 => Event::PointerUp { pointer, position },
        8 => Event::Scroll { position, delta: Point::new(3.0, dice.below(300) as f32 - 100.0) },
        9..12 => Event::Key(KEYS[dice.below(KEYS.len())]),
        12 => Event::Key(Key::Character(['a', 'z', 'l', 'd', '/', 'k', 'x', 'v'][dice.below(8)])),
        13 => Event::Text(WORDS[dice.below(WORDS.len())].to_owned()),
        14 => Event::Modifiers(Modifiers {
            shift: dice.odds(2),
            alt: dice.odds(3),
            control: dice.odds(4),
            meta: dice.odds(3),
        }),
        15 => Event::Compose(WORDS[dice.below(WORDS.len())].to_owned()),
        16 => Event::Nav([Direction::Up, Direction::Down, Direction::Left, Direction::Right][dice.below(4)]),
        _ => {
            ui.handle(Event::Button { button: PointerButton::Secondary, down: true, position, kind });
            ui.handle(Event::Secondary { position });
            if dice.odds(2) { Event::Back } else { Event::LetGo }
        }
    };
    ui.handle(event);
}

#[test]
fn nothing_that_happens_panics() {
    never_panics(made);
}

#[test]
fn nor_does_it_with_a_panel() {
    for room in [Room::new(), Room::round()] {
        never_panics(|spec| room.made(spec));
    }
}

fn never_panics(made: impl Fn(&Spec) -> Element<()>) {
    let fonts = fonts();
    for seed in seeds(300) {
        let done = catch_unwind(AssertUnwindSafe(|| {
            let (mut dice, mut unique) = (Dice::new(seed), 0);
            let mut now = page(&mut dice, &mut unique, true);
            let mut ui = Ui::new(Size::new(300.0, 200.0), made(&now));
            if seed % 2 == 0 {
                ui = ui.with_measure(fonts.clone());
            }
            for _ in 0..60 {
                match dice.below(10) {
                    0 => {
                        change(&mut dice, &mut now, true, &mut unique);
                        ui.set_root(made(&now));
                    }
                    1 => ui.resize(Size::new(dice.below(300) as f32, dice.below(200) as f32)),
                    _ => happens(&mut ui, &mut dice),
                }
                ui.tick(1.0 / 60.0);
                ui.access_tree();
                ui.display_list();
            }
        }));
        assert!(done.is_ok(), "seed {seed}");
    }
}

#[test]
fn whatever_happens_it_is_as_though_it_were_new() {
    stays_as_new(made);
}

#[test]
fn so_it_is_with_a_panel() {
    for room in [Room::new(), Room::round()] {
        stays_as_new(|spec| room.made(spec));
    }
}

fn stays_as_new(made: impl Fn(&Spec) -> Element<()>) {
    let late = include_bytes!("fonts/ComicNeue-Bold.ttf");
    for seed in seeds(300) {
        let (mut dice, mut unique) = (Dice::new(seed), 0);
        let mut now = told_heights(page(&mut dice, &mut unique, false), false);
        let mut ui = Ui::new(Size::new(300.0, 200.0), made(&now));
        let fonts = fonts();
        if seed % 3 == 0 {
            ui = ui.with_measure(fonts.clone());
        }
        if seed % 4 > 0 {
            ui.set_pixel_snap(Some([1.0, 1.5, 2.0][seed as usize % 3]));
        }
        for step in 0..40 {
            let (did, before) = (dice.below(24), now.clone());
            match did {
                0..5 => {
                    change(&mut dice, &mut now, false, &mut unique);
                    now = told_heights(now, false);
                    ui.set_root(made(&now));
                }
                5 => ui.resize(Size::new(dice.below(300) as f32, dice.below(200) as f32)),
                6 if dice.odds(4) => {
                    let family = fonts.load(late.to_vec());
                    fonts.prefer(&[&family]);
                }
                7 => {
                    let nodes = &ui.layout().nodes;
                    let id = (!nodes.is_empty()).then(|| nodes[dice.below(nodes.len())].id);
                    ui.set_focus(id);
                }
                8 => ui.set_natives(
                    [Natives::None, Natives::All, Natives::Named(vec!["web".into()].into())][dice.below(3)].clone(),
                ),
                _ => happens(&mut ui, &mut dice),
            }
            ui.tick(1.0 / 60.0);
            if dice.odds(2) {
                ui.display_list();
            }
            if let Err(why) = ui.check() {
                panic!("seed {seed}, step {step}, doing {did}: {why}\nfrom {before:?}\nto {now:?}");
            }
        }
    }
}
