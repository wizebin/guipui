//! Interfaces made at random, for what nobody thought to test. `GUIPUI_SEEDS=20000` tries more of them.

use std::env;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};

use guipui::component::{Cx, component};
use guipui::element::{Code, Element, column, hscroll, input, list, row, scroll, stack, text, tiles, wrap};
use guipui::event::{Direction, Event, Key, Modifiers, PointerButton, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::style::{Align, Float, Justify, Length};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;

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
    let kind = if depth == 0 { dice.below(3) } else { dice.below(12) };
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
                if repeats || kind != 11 { inner } else { bare(inner) }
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
    if spec.kind == 11 {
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
    if spec.kind == 10 {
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

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("fonts/Anton-Regular.ttf").to_vec());
    fonts
}

fn seeds(usual: u64) -> std::ops::RangeInclusive<u64> {
    1..=env::var("GUIPUI_SEEDS").ok().and_then(|seeds| seeds.parse().ok()).unwrap_or(usual)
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
    let fonts = fonts();
    for seed in seeds(150) {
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
