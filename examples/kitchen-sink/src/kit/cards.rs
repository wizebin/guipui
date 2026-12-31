use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::PI;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use guipui::animation::Feel;
use guipui::component::{Callback, Cx, State};
use guipui::element::{Element, MotionInput, column, row, spacer, stack, svg, text};
use guipui::event::{Key, PointerEvent, PointerPhase, Shortcut};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::image::Svg;
use guipui::paint::projection::Turn;
use guipui::paint::shader::Effect;
use guipui::paint::{Border, Color, Paint, Pose, Sides, Transform};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui::ui::layout::Place;
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::kit::shaders::{dissolve, foil};
use crate::kit::spring::Spring;

const CARD: Size = Size { width: 96.0, height: 136.0 };
const TABLE_HEIGHT: f32 = 440.0;
const HELD: usize = 8;
const MOST: usize = 5;
const TABLED_SECONDS: f32 = 1.7;
const BURN_SECONDS: f32 = 0.7;
const SLACK: f32 = 6.0;
const PAPER: Color = Color::hex(0xfb_f7ee);
const INK: Color = Color::hex(0x23_2838);
const RED: Color = Color::hex(0xc8_2f3f);
const FELT: Color = Color::hex(0x1f_6b57);
const DEEP: Color = Color::hex(0x10_3a33);

const HEART: &str = r##"<path fill="#c82f3f" d="M12 21C5 15 2 11.5 2 7.8 2 4.9 4.2 3 6.8 3 9 3 10.9 4.2 12 6.2 13.1 4.2 15 3 17.2 3 19.8 3 22 4.9 22 7.8 22 11.5 19 15 12 21Z"/>"##;
const DIAMOND: &str = r##"<path fill="#c82f3f" d="M12 1.5 20 12 12 22.5 4 12Z"/>"##;
const SPADE: &str = r##"<path fill="#232838" d="M12 2C17 7.5 21.5 10.5 21.5 14.6 21.5 17.3 19.5 19 17.2 19 15.4 19 13.9 18.1 13 16.7 13.2 19.2 14.2 21 15.6 22H8.4C9.8 21 10.8 19.2 11 16.7 10.1 18.1 8.6 19 6.8 19 4.5 19 2.5 17.3 2.5 14.6 2.5 10.5 7 7.5 12 2Z"/>"##;
const CLUB: &str = r##"<path fill="#232838" d="M12 11C12.3 17 13.2 20 15.4 22H8.6C10.8 20 11.7 17 12 11Z"/><circle fill="#232838" cx="12" cy="7" r="4.9"/><circle fill="#232838" cx="6.6" cy="14" r="4.9"/><circle fill="#232838" cx="17.4" cy="14" r="4.9"/>"##;

static SUITS: LazyLock<[Arc<Svg>; 4]> = LazyLock::new(|| {
    [SPADE, HEART, CLUB, DIAMOND].map(|shape| {
        let whole = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{shape}</svg>"#);
        Arc::new(Svg::parse(whole.as_bytes()).expect("the shapes above are valid"))
    })
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Suit {
    Spades,
    Hearts,
    Clubs,
    Diamonds,
}

impl Suit {
    const ALL: [Suit; 4] = [Suit::Spades, Suit::Hearts, Suit::Clubs, Suit::Diamonds];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Card {
    pub rank: u8,
    pub suit: Suit,
}

impl Card {
    fn mark(self) -> String {
        match self.rank {
            11 => "J".to_owned(),
            12 => "Q".to_owned(),
            13 => "K".to_owned(),
            14 => "A".to_owned(),
            rank => rank.to_string(),
        }
    }

    fn name(self) -> String {
        let rank = match self.rank {
            11 => "Jack".to_owned(),
            12 => "Queen".to_owned(),
            13 => "King".to_owned(),
            14 => "Ace".to_owned(),
            rank => rank.to_string(),
        };
        format!("{rank} of {:?}", self.suit).to_lowercase()
    }

    fn chips(self) -> u32 {
        match self.rank {
            14 => 11,
            rank => u32::from(rank.min(10)),
        }
    }

    fn shines(self) -> bool {
        self.rank >= 11 && (self.rank as usize + self.suit as usize).is_multiple_of(3)
    }

    fn ink(self) -> Color {
        if matches!(self.suit, Suit::Hearts | Suit::Diamonds) { RED } else { INK }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scored {
    pub name: &'static str,
    pub chips: u32,
    pub times: u32,
}

pub fn score(cards: &[Card]) -> Scored {
    let mut ranks: BTreeMap<u8, usize> = BTreeMap::new();
    for card in cards {
        *ranks.entry(card.rank).or_default() += 1;
    }
    let mut alike: Vec<usize> = ranks.values().copied().collect();
    alike.sort_unstable_by(|one, other| other.cmp(one));
    let flush = cards.len() == MOST && cards.iter().all(|card| card.suit == cards[0].suit);
    let (lowest, highest) = (ranks.keys().next().copied(), ranks.keys().last().copied());
    let run = lowest.zip(highest).is_some_and(|(lowest, highest)| highest - lowest == 4);
    let from_ace = ranks.keys().copied().eq([2, 3, 4, 5, 14]);
    let straight = ranks.len() == MOST && (run || from_ace);
    let (name, chips, times, least) = match (straight, flush, alike.as_slice()) {
        (true, true, _) => ("Straight flush", 100, 8, 1),
        (_, _, [4, ..]) => ("Four of a kind", 60, 7, 4),
        (_, _, [3, 2, ..]) => ("Full house", 40, 4, 2),
        (_, true, _) => ("Flush", 35, 4, 1),
        (true, ..) => ("Straight", 30, 4, 1),
        (_, _, [3, ..]) => ("Three of a kind", 30, 3, 3),
        (_, _, [2, 2, ..]) => ("Two pair", 20, 2, 2),
        (_, _, [2, ..]) => ("Pair", 10, 2, 2),
        (_, _, [_, ..]) => ("High card", 5, 1, 1),
        _ => ("Nothing", 0, 0, 1),
    };
    let counts = |card: &&Card| match name {
        "High card" => Some(card.rank) == highest,
        _ => ranks[&card.rank] >= least,
    };
    Scored { name, chips: chips + cards.iter().filter(counts).map(|card| card.chips()).sum::<u32>(), times }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Lie {
    middle: Point,
    angle: f32,
    over: f32,
    size: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Deck,
    Hand { place: usize, of: usize, picked: bool },
    Table { place: usize, of: usize },
    Held(Point),
    Gone,
}

fn hand_gap(of: usize, table: Size) -> f32 {
    ((table.width - CARD.width - 28.0) / (of.max(2) - 1) as f32).clamp(8.0, 78.0)
}

fn from_middle(place: usize, of: usize) -> f32 {
    place as f32 - (of as f32 - 1.0) * 0.5
}

impl Spot {
    fn lie(self, table: Size) -> Option<Lie> {
        let top = CARD.height * 0.5 + 22.0;
        let deck = Point::new(table.width - CARD.width * 0.5 - 18.0, top);
        let flat = Lie { middle: deck, angle: 0.0, over: 0.0, size: 1.0 };
        Some(match self {
            Spot::Deck => Lie { over: PI, ..flat },
            Spot::Gone => return None,
            Spot::Held(at) => Lie { middle: at, size: 1.08, ..flat },
            Spot::Table { place, of } => {
                let room = table.width - CARD.width - 36.0;
                let gap = ((room - CARD.width - 18.0) / (of.max(2) - 1) as f32).clamp(8.0, CARD.width + 8.0);
                Lie { middle: Point::new(room * 0.5 + 9.0 + from_middle(place, of) * gap, top + 8.0), ..flat }
            }
            Spot::Hand { place, of, picked } => {
                let (gap, along) = (hand_gap(of, table), from_middle(place, of));
                let angle = along * 0.045;
                let raised = if picked { 34.0 } else { 0.0 };
                let dip = along * along * gap * 0.0225;
                let middle = Point::new(table.width * 0.5 + along * gap, table.height - CARD.height * 0.5 - 34.0 + dip);
                let middle = middle + Point::new(raised * angle.sin(), -raised * angle.cos());
                Lie { middle, angle, ..flat }
            }
        })
    }
}

#[derive(Clone)]
struct Moving {
    springs: [Spring; 7],
    since: Arc<Mutex<(Option<f32>, Option<f32>)>>,
    wait: f32,
}

impl PartialEq for Moving {
    fn eq(&self, other: &Moving) -> bool {
        Arc::ptr_eq(&self.since, &other.since)
    }
}

impl Moving {
    fn new(wait: f32) -> Moving {
        let feel = Feel { stiffness: 170.0, damping: 21.0 };
        let springs = std::array::from_fn(|_| Spring::new(0.0, feel));
        Moving { springs, since: Arc::default(), wait }
    }

    fn aim(&self, parts: [f32; 7], jump: bool) {
        for (spring, part) in self.springs.iter().zip(parts) {
            if jump { spring.jump(part) } else { spring.aim(part) }
        }
    }

    fn pose(&self, input: &MotionInput, spot: Spot, table: Rect, tilt: Point, back: bool) -> Pose {
        let mut since = self.since.lock().unwrap_or_else(PoisonError::into_inner);
        let new = since.0.is_none();
        let waiting = input.time - *since.0.get_or_insert(input.time) < self.wait;
        let spot = if new || waiting { Spot::Deck } else { spot };
        if let Some(lie) = spot.lie(table.size()) {
            let parts = [lie.middle.x, lie.middle.y, lie.angle, lie.over, lie.size, tilt.x, tilt.y];
            self.aim(parts, new);
        }
        let moved = self.springs.each_ref().map(|spring| spring.at(input.time));
        let [x, y, angle, over, size, across, down] = moved.map(|(value, _)| value);
        let side = if back { Turn::across(PI) } else { Turn::NONE };
        let transform = Transform {
            translate: Point::new(x - CARD.width * 0.5, y - CARD.height * 0.5),
            scale: Point::new(size, size),
            rotate: angle,
            turn: side.then(Turn::across(over + across)).then(Turn::down(down)),
            distance: 600.0,
            one_sided: true,
            ..Transform::default()
        };
        Pose { transform, settled: !waiting && !new && moved.iter().all(|(_, still)| *still) }
    }

    fn burning(&self, input: &MotionInput) -> Effect {
        let mut since = self.since.lock().unwrap_or_else(PoisonError::into_inner);
        let burnt = (input.time - *since.1.get_or_insert(input.time)) / BURN_SECONDS;
        let effect = dissolve(burnt.min(1.0)).reach(SHADOW);
        if burnt < 1.0 { effect.moving() } else { effect }
    }
}

const LEAN: f32 = 1.2;
const SHADOW: f32 = 14.0;

#[derive(Clone, PartialEq)]
struct Dealt {
    card: Card,
    moving: Moving,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    card: Card,
    from: Point,
    offset: Point,
    at: Point,
    down: bool,
    moved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Pick(Card),
    Shift(Card, bool),
    Over(Card, Point),
    Leave(Card),
    Hold(Card, Point, Point),
    Drag(Point, Size),
    Drop,
}

#[derive(Clone, PartialEq)]
pub struct Game {
    deck: Vec<Card>,
    hand: Vec<Dealt>,
    picked: BTreeSet<Card>,
    table: Vec<Dealt>,
    gone: Vec<Dealt>,
    over: Option<(Card, Point)>,
    drag: Option<Drag>,
    turn: u32,
    burns: u32,
    chance: u32,
    pub played: Option<Scored>,
    pub total: u32,
}

impl Default for Game {
    fn default() -> Game {
        Game::new(7)
    }
}

impl Game {
    pub fn new(chance: u32) -> Game {
        let mut game = Game {
            deck: Vec::new(),
            hand: Vec::new(),
            picked: BTreeSet::new(),
            table: Vec::new(),
            gone: Vec::new(),
            over: None,
            drag: None,
            turn: 0,
            burns: 0,
            chance,
            played: None,
            total: 0,
        };
        game.deal();
        game
    }

    fn below(&mut self, count: usize) -> usize {
        self.chance = self.chance.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.chance >> 8) as usize % count
    }

    fn shuffle(&mut self) {
        let out: BTreeSet<Card> =
            [&self.hand, &self.table, &self.gone].into_iter().flatten().map(|it| it.card).collect();
        let all = Suit::ALL.into_iter().flat_map(|suit| (2..=14).map(move |rank| Card { rank, suit }));
        self.deck = all.filter(|card| !out.contains(card)).collect();
        for place in (1..self.deck.len()).rev() {
            let other = self.below(place + 1);
            self.deck.swap(place, other);
        }
    }

    fn deal(&mut self) {
        let mut wait = 0.0;
        while self.hand.len() < HELD {
            if self.deck.is_empty() {
                self.shuffle();
            }
            let Some(card) = self.deck.pop() else { return };
            wait += 0.08;
            self.hand.push(Dealt { card, moving: Moving::new(wait) });
        }
    }

    pub fn left(&self) -> usize {
        self.deck.len()
    }

    pub fn chosen(&self) -> Option<Scored> {
        let cards: Vec<Card> = self.picked.iter().copied().collect();
        (!cards.is_empty()).then(|| score(&cards))
    }

    pub fn playing(&self) -> bool {
        !self.table.is_empty()
    }

    fn take(&mut self) -> Vec<Dealt> {
        let picked = std::mem::take(&mut self.picked);
        let (taken, kept) = std::mem::take(&mut self.hand).into_iter().partition(|dealt| picked.contains(&dealt.card));
        self.hand = kept;
        taken
    }

    pub fn play(&mut self) {
        if self.playing() || self.picked.is_empty() {
            return;
        }
        self.played = self.chosen();
        self.total += self.played.map_or(0, |played| played.chips * played.times);
        self.table = self.take();
        self.turn += 1;
    }

    pub fn discard(&mut self) {
        if self.picked.is_empty() {
            return;
        }
        let taken = self.take();
        self.burn(taken);
        self.deal();
    }

    fn burn(&mut self, cards: Vec<Dealt>) {
        self.gone.extend(cards);
        self.burns += 1;
    }

    fn clear(&mut self) {
        if self.table.is_empty() {
            return;
        }
        let table = std::mem::take(&mut self.table);
        self.burn(table);
        self.deal();
    }

    pub fn sort_by_rank(&mut self) {
        self.hand.sort_by_key(|dealt| (14 - dealt.card.rank, dealt.card.suit));
    }

    pub fn sort_by_suit(&mut self) {
        self.hand.sort_by_key(|dealt| (dealt.card.suit, 14 - dealt.card.rank));
    }

    fn place_of(&self, card: Card) -> Option<usize> {
        self.hand.iter().position(|dealt| dealt.card == card)
    }

    fn put(&mut self, card: Card, place: usize) {
        if let Some(from) = self.place_of(card) {
            let dealt = self.hand.remove(from);
            self.hand.insert(place.min(self.hand.len()), dealt);
        }
    }

    pub fn make(&mut self, step: Move) {
        match step {
            Move::Pick(card) => {
                let dragged = self.drag.take().is_some_and(|drag| drag.moved);
                if !dragged && !self.picked.remove(&card) && self.picked.len() < MOST {
                    self.picked.insert(card);
                }
            }
            Move::Shift(card, right) => {
                let Some(place) = self.place_of(card) else { return };
                self.put(card, if right { place + 1 } else { place.saturating_sub(1) });
            }
            Move::Leave(card) => self.over = self.over.filter(|(over, _)| *over != card),
            Move::Over(card, at) => {
                self.over = Some((card, at));
                self.drag = self.drag.filter(|drag| drag.down);
            }
            Move::Hold(card, at, offset) => {
                self.drag = Some(Drag { card, from: at, offset, at, down: true, moved: false })
            }
            Move::Drag(at, table) => {
                let of = self.hand.len();
                let Some(drag) = &mut self.drag else { return };
                let far = at - drag.from;
                drag.at = at;
                drag.moved |= far.x.hypot(far.y) > SLACK;
                if drag.moved {
                    let along = (at.x + drag.offset.x - table.width * 0.5) / hand_gap(of, table);
                    let place = (along + (of as f32 - 1.0) * 0.5).round().clamp(0.0, of as f32 - 1.0);
                    let card = drag.card;
                    self.put(card, place as usize);
                }
            }
            Move::Drop => {
                if let Some(drag) = &mut self.drag {
                    drag.down = false;
                }
            }
        }
    }

    fn held_at(&self, card: Card) -> Option<Point> {
        let drag = self.drag.filter(|drag| drag.card == card && drag.moved && drag.down)?;
        Some(drag.at + drag.offset)
    }
}

pub fn game(cx: &mut Cx) -> State<Game> {
    let game = cx.state("game", Game::default);
    let (clear, forget) = (game.update(Game::clear), game.update(|game| game.gone.clear()));
    cx.effect("clear", game.get().turn, move |effects| effects.after(TABLED_SECONDS, clear));
    cx.effect("forget", game.get().burns, move |effects| effects.after(BURN_SECONDS + 0.1, forget));
    game
}

fn mark<M: Clone>(card: Card) -> Element<M> {
    column()
        .align(Align::Center)
        .gap(1)
        .child(text(card.mark()).font_size(19).weight(700).color(card.ink()))
        .child(svg(SUITS[card.suit as usize].clone()).size(13, 13))
}

fn sheet<M: Clone>(key: &str) -> Element<M> {
    let shade = Color::BLACK.with_alpha(0.35);
    column().key(key).absolute().size(CARD.width, CARD.height).radius(10).soft_shadow(shade, Point::new(0.0, 3.0), 10)
}

fn front<M: Clone>(card: Card, focus: Color) -> Element<M> {
    let ring = move |paint: Paint| Paint { border: Some(Border { width: 3.0, colors: Sides::all(focus) }), ..paint };
    let other_way_up = Transform { rotate: PI, ..Transform::default() };
    sheet("front")
        .pad(7)
        .background(PAPER)
        .border(1, INK.with_alpha(0.2))
        .focused(ring)
        .child(row().child(mark(card)))
        .child(
            row()
                .expand(1)
                .align(Align::Center)
                .justify(Justify::Center)
                .child(svg(SUITS[card.suit as usize].clone()).size(38, 38)),
        )
        .child(row().child(spacer()).child(mark(card).transform(other_way_up)))
}

fn back<M: Clone>() -> Element<M> {
    let (light, dark) = (Color::hex(0x4a_63c4), Color::hex(0x25_3277));
    let inside = column().expand(1).radius(5).border(1.5, PAPER.with_alpha(0.45));
    sheet("back").pad(7).gradient(light, dark, 1.0).border(2, PAPER).decorative().child(inside)
}

struct Seat {
    dealt: Dealt,
    spot: Spot,
    tilt: Point,
    table: Place,
}

impl Seat {
    fn sides<M: Clone>(self, front: Element<M>) -> Element<M> {
        let Seat { dealt, spot, tilt, table } = self;
        let (under, below) = (dealt.moving.clone(), table.clone());
        let shown = front.motion(move |input| dealt.moving.pose(input, spot, table.get(), tilt, false));
        let hidden = back().motion(move |input| under.pose(input, spot, below.get(), tilt, true));
        let key = format!("{:?}", dealt.card);
        stack().key(key).absolute().size(CARD.width, CARD.height).child(shown).child(hidden)
    }
}

#[component]
pub fn cards<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    game: Game,
    #[prop(default = Callback::Nothing)] on_move: Callback<Move, M>,
) -> Element<M> {
    let theme = theme(cx);
    let table = cx.state("table", Place::default).get().clone();
    let of = game.hand.len();
    let seat = |dealt: &Dealt, spot: Spot, tilt: Point| Seat { dealt: dealt.clone(), spot, tilt, table: table.clone() };
    let gone = game.gone.iter().map(|dealt| {
        let burning = dealt.moving.clone();
        let burnt = front(dealt.card, theme.focus).decorative().effect_by(move |input| burning.burning(input));
        seat(dealt, Spot::Gone, Point::ZERO).sides(burnt)
    });
    let played = game.table.iter().enumerate().map(|(place, dealt)| {
        let shown = shining(dealt.card, front(dealt.card, theme.focus)).label(dealt.card.name());
        seat(dealt, Spot::Table { place, of: game.table.len() }, Point::ZERO).sides(shown)
    });
    let mut held = None;
    let mut hand = Vec::with_capacity(of);
    for (place, dealt) in game.hand.iter().enumerate() {
        let card = dealt.card;
        let picked = game.picked.contains(&card);
        let dragged = game.held_at(card);
        let spot = dragged.map_or(Spot::Hand { place, of, picked }, Spot::Held);
        let tilt = game.over.filter(|(over, _)| *over == card && dragged.is_none()).map_or(Point::ZERO, |(_, at)| at);
        let (over, left, pressed, shifted, steered) =
            (on_move.clone(), on_move.clone(), on_move.clone(), on_move.clone(), on_move.clone());
        let lean = move |event: &PointerEvent| {
            let across = (event.local.x / event.size.width - 0.5).clamp(-0.5, 0.5);
            let down = (event.local.y / event.size.height - 0.5).clamp(-0.5, 0.5);
            over.call(Move::Over(card, Point::new(across * LEAN, down * LEAN)))
        };
        let (follow, stage) = (on_move.clone(), table.clone());
        let follow = move |event: &PointerEvent| {
            let stage = stage.get();
            let at = event.position - Point::new(stage.x, stage.y);
            follow.call(match event.phase {
                PointerPhase::Down => {
                    let middle = Point::new(event.size.width * 0.5, event.size.height * 0.5);
                    Move::Hold(card, at, middle - event.local)
                }
                PointerPhase::Move => Move::Drag(at, stage.size()),
                PointerPhase::Up => Move::Drop,
            })
        };
        let shift = move |pressed: Shortcut| match (pressed.modifiers.alt, pressed.key) {
            (true, Key::Left) => Some(steered.call(Move::Shift(card, false))),
            (true, Key::Right) => Some(steered.call(Move::Shift(card, true))),
            _ => None,
        };
        let shown = shining(card, front(card, theme.focus))
            .label(card.name())
            .selected(picked)
            .cursor(Cursor::Pointer)
            .on_press(pressed.call(Move::Pick(card)))
            .on_pointer(follow)
            .on_move(lean)
            .on_hover(move |inside| (!inside).then(|| left.call(Move::Leave(card))))
            .on_shortcut(shift)
            .action("move_left", "Moves it to the left in the hand.", shifted.call(Move::Shift(card, false)))
            .action("move_right", "Moves it to the right in the hand.", shifted.call(Move::Shift(card, true)));
        let seated = seat(dealt, spot, tilt).sides(shown);
        if dragged.is_some() { held = Some(seated) } else { hand.push(seated) }
    }
    let pile = (0..game.left().div_ceil(13).min(4)).map(|high| {
        let table = table.clone();
        let raised = high as f32 * -2.5;
        back().key(format!("pile-{high}")).motion(move |_| {
            let middle = Spot::Deck.lie(table.get().size()).map_or(Point::ZERO, |lie| lie.middle);
            let corner = Point::new(middle.x - CARD.width * 0.5, middle.y - CARD.height * 0.5 + raised);
            Transform { translate: corner, ..Transform::default() }.settled()
        })
    });
    stack()
        .key(name)
        .place_in(&table)
        .width(Length::Fill(1.0))
        .height(TABLE_HEIGHT)
        .radius(theme.radius)
        .gradient(FELT, DEEP, 1.2)
        .clip()
        .children(pile)
        .children(gone)
        .children(played)
        .children(hand)
        .child(held)
}

fn shining<M: Clone>(card: Card, front: Element<M>) -> Element<M> {
    if card.shines() { front.effect(foil().reach(SHADOW)) } else { front }
}

#[cfg(test)]
mod tests {
    use guipui::geometry::{Point, Size};

    use super::{Card, Game, HELD, Move, Spot, Suit, score};

    fn made(cards: &[(u8, Suit)]) -> (&'static str, u32) {
        let cards: Vec<Card> = cards.iter().map(|(rank, suit)| Card { rank: *rank, suit: *suit }).collect();
        let scored = score(&cards);
        (scored.name, scored.chips * scored.times)
    }

    #[test]
    fn hands_are_known_and_only_the_cards_that_count_do() {
        use Suit::{Clubs, Diamonds, Hearts, Spades};
        assert_eq!(made(&[(9, Clubs), (14, Spades)]), ("High card", 16));
        assert_eq!(made(&[(9, Clubs), (9, Spades), (13, Hearts)]), ("Pair", 56));
        assert_eq!(made(&[(9, Clubs), (9, Spades), (13, Hearts), (13, Clubs)]).0, "Two pair");
        assert_eq!(made(&[(4, Clubs), (4, Spades), (4, Hearts)]), ("Three of a kind", 126));
        assert_eq!(made(&[(14, Clubs), (2, Spades), (3, Hearts), (4, Clubs), (5, Clubs)]).0, "Straight");
        assert_eq!(made(&[(10, Clubs), (11, Spades), (12, Hearts), (13, Clubs), (14, Clubs)]).0, "Straight");
        assert_eq!(made(&[(2, Hearts), (9, Hearts), (3, Hearts), (4, Hearts), (5, Hearts)]).0, "Flush");
        assert_eq!(made(&[(2, Hearts), (2, Clubs), (3, Hearts), (3, Clubs), (3, Diamonds)]).0, "Full house");
        assert_eq!(made(&[(2, Hearts), (2, Clubs), (2, Spades), (2, Diamonds), (9, Hearts)]).0, "Four of a kind");
        assert_eq!(made(&[(6, Hearts), (7, Hearts), (8, Hearts), (9, Hearts), (10, Hearts)]).0, "Straight flush");
        assert_eq!(made(&[(6, Hearts), (7, Hearts), (8, Hearts), (9, Hearts)]).0, "High card");
    }

    #[test]
    fn played_cards_are_replaced_and_no_card_is_ever_twice() {
        let mut game = Game::new(3);
        for _ in 0..40 {
            let card = game.hand[2].card;
            game.make(Move::Pick(card));
            game.play();
            assert!(game.playing());
            game.clear();
            let mut cards: Vec<Card> =
                game.hand.iter().chain(&game.gone).map(|dealt| dealt.card).chain(game.deck.clone()).collect();
            let count = cards.len();
            cards.sort();
            cards.dedup();
            assert_eq!((game.hand.len(), cards.len()), (HELD, count));
            game.gone.clear();
        }
    }

    #[test]
    fn leaving_a_card_for_the_next_keeps_the_next_leaning() {
        let mut game = Game::new(3);
        let [one, other] = [game.hand[0].card, game.hand[1].card];
        game.make(Move::Over(one, Point::new(0.1, 0.0)));
        game.make(Move::Over(other, Point::new(0.2, 0.0)));
        game.make(Move::Leave(one));
        assert_eq!(game.over, Some((other, Point::new(0.2, 0.0))));
        game.make(Move::Leave(other));
        assert_eq!(game.over, None);
    }

    #[test]
    fn a_dragged_card_takes_its_new_place_and_is_not_picked() {
        let mut game = Game::new(3);
        let table = Size::new(700.0, 440.0);
        let card = game.hand[0].card;
        let start = Spot::Hand { place: 0, of: HELD, picked: false }.lie(table).unwrap().middle;
        let end = Spot::Hand { place: 5, of: HELD, picked: false }.lie(table).unwrap().middle;
        game.make(Move::Hold(card, start, Point::ZERO));
        game.make(Move::Drag(end, table));
        assert_eq!(game.held_at(card), Some(end));
        game.make(Move::Drop);
        game.make(Move::Pick(card));
        assert_eq!((game.hand[5].card, game.chosen(), game.held_at(card)), (card, None, None));
        game.make(Move::Pick(card));
        assert!(game.chosen().is_some());
    }
}
