use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Cx, Setter};
use guipui::element::{Element, column, hscroll, row, spacer, stack, text};
use guipui::event::Direction;
use guipui::geometry::Insets;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::style::{Align, Float};
use guipui_macros::component;

use guipui_widgets::dates::Date;

const CELL: f32 = 10.0;
const PITCH: f32 = 13.0;
const LABELS: f32 = 34.0;
const MONTH_ROW: f32 = 18.0;
const SMALL: f32 = 12.0;

pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contribution {
    pub date: Date,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContributionLook {
    pub background: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub bubble: Color,
    pub levels: [Color; 5],
}

impl ContributionLook {
    pub const DARK: ContributionLook = ContributionLook {
        background: Color::hex(0x0d_1117),
        line: Color::hex(0x3d_444d),
        text: Color::hex(0xf0_f6fc),
        muted: Color::hex(0x91_98a1),
        bubble: Color::hex(0x6e_7681),
        levels: [
            Color::hex(0x15_1b23),
            Color::hex(0x03_3a16),
            Color::hex(0x19_6c2e),
            Color::hex(0x2e_a043),
            Color::hex(0x56_d364),
        ],
    };
    pub const LIGHT: ContributionLook = ContributionLook {
        background: Color::WHITE,
        line: Color::hex(0xd0_d7de),
        text: Color::hex(0x1f_2328),
        muted: Color::hex(0x65_6d76),
        bubble: Color::hex(0x24_292f),
        levels: [
            Color::hex(0xeb_edf0),
            Color::hex(0x9b_e9a8),
            Color::hex(0x40_c463),
            Color::hex(0x30_a14e),
            Color::hex(0x21_6e39),
        ],
    };
}

impl Default for ContributionLook {
    fn default() -> ContributionLook {
        ContributionLook::DARK
    }
}

pub fn level(count: u32, most: u32) -> usize {
    if count == 0 { 0 } else { (count as usize * 4).div_ceil(most.max(1) as usize).clamp(1, 4) }
}

fn month_labels(first: Date, days: usize) -> Vec<(usize, &'static str)> {
    let lead = first.weekday();
    let mut labels: Vec<(usize, &'static str)> = Vec::new();
    let mut known = None;
    for week in 0..(lead + days).div_ceil(7) {
        let date = first.plus_days((week * 7).saturating_sub(lead) as i64);
        if known != Some(date.month()) {
            known = Some(date.month());
            if labels.last().is_some_and(|(before, _)| week - before < 2) {
                labels.pop();
            }
            labels.push((week, &MONTHS[date.month() as usize - 1][..3]));
        }
    }
    labels
}

fn counted(count: u32) -> String {
    match count {
        0 => "No contributions".to_owned(),
        1 => "1 contribution".to_owned(),
        count => format!("{count} contributions"),
    }
}

fn words(day: &Contribution) -> String {
    format!("{} on {} {}", counted(day.count), MONTHS[day.date.month() as usize - 1], day.date.day())
}

fn swatch<M: Clone>(look: &ContributionLook, level: usize) -> Element<M> {
    column().size(CELL, CELL).shrink(0).radius(2).background(look.levels[level])
}

fn bubble<M: Clone>(look: &ContributionLook, day: &Contribution) -> Element<M> {
    row()
        .key("bubble")
        .pad_xy(9, 6)
        .radius(6)
        .background(look.bubble)
        .float(Float::above().align(Align::Center).gap(6))
        .child(text(words(day)).font_size(SMALL).color(Color::WHITE))
}

fn square<M: Clone + Send + Sync + 'static>(
    look: &ContributionLook,
    key: String,
    (place, day): (usize, &Contribution),
    most: u32,
    lit: Option<usize>,
    light: Setter<Option<usize>>,
) -> Element<M> {
    let here = lit == Some(place);
    let square = swatch(look, level(day.count, most)).key(key).role(Role::Cell).label(words(day)).selected(here);
    let square = if here { square.border(1, look.text) } else { square };
    square
        .on_hover(move |over| {
            light.update(move |lit| match over {
                true => *lit = Some(place),
                false => *lit = lit.filter(|other| *other != place),
            })
        })
        .child(here.then(|| bubble(look, day)))
}

#[component]
pub fn contributions<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    days: Arc<Vec<Contribution>>,
    look: ContributionLook,
    note: String,
) -> Element<M> {
    let lit = cx.state("lit", || None::<usize>);
    let (at, light) = (*lit.get(), lit.setter());
    let Some(first) = days.first().map(|day| day.date) else { return column() };
    let most = days.iter().map(|day| day.count).max().unwrap_or(0);
    let total: u32 = days.iter().map(|day| day.count).sum();
    let (count, lead) = (days.len(), first.weekday());
    let weeks = (lead + count).div_ceil(7);
    let small = |words: &str, color: Color| text(words).font_size(SMALL).color(color);
    let months = month_labels(first, count).into_iter().map(|(week, month)| {
        let left = LABELS + week as f32 * PITCH;
        small(month, look.text).absolute().margin(Insets { left, ..Insets::ZERO })
    });
    let weekdays = ["", "Mon", "", "Wed", "", "Fri", ""];
    let weekdays = weekdays.map(|day| row().height(CELL).align(Align::Center).child(small(day, look.text)));
    let columns = (0..weeks).map(|week| {
        column().gap(PITCH - CELL).width(CELL).children((0..7).map(|weekday| {
            let place = (week * 7 + weekday).checked_sub(lead).filter(|place| *place < count);
            match place {
                Some(place) => square(&look, format!("{name}-{place}"), (place, &days[place]), most, at, light),
                None => column().size(CELL, CELL),
            }
        }))
    });
    let steer = move |direction: Direction| {
        let from = at.unwrap_or(count - 1) as i64;
        let by = match direction {
            Direction::Up => -1,
            Direction::Down => 1,
            Direction::Left => -7,
            Direction::Right => 7,
        };
        usize::try_from(from + by).ok().filter(|place| *place < count).map(|place| light.set(Some(place)))
    };
    let ring = |color: Color| Border { width: 2.0, colors: Sides::all(color) };
    let squares = row()
        .key(format!("{name}-days"))
        .gap(PITCH - CELL)
        .paint(Paint { border: Some(ring(look.levels[4].with_alpha(0.0))), radius: 5.0, ..Paint::default() })
        .focused(|paint| Paint { border: Some(ring(look.levels[4])), ..paint })
        .focusable(true)
        .on_nav(steer)
        .on_focus(move |focused| light.update(move |lit| *lit = if focused { lit.or(Some(count - 1)) } else { None }))
        .role(Role::Grid)
        .label(format!("{} in the last year", counted(total)))
        .children(columns);
    let edge = Border { width: 1.0, colors: Sides::all(look.line) };
    let legend = (0..look.levels.len()).map(|level| swatch(&look, level));
    column()
        .key(name)
        .padding(Insets { top: 14.0, right: 14.0, bottom: 14.0, left: 14.0 })
        .gap(12)
        .paint(Paint { background: Some(look.background), border: Some(edge), radius: 6.0, ..Paint::default() })
        .child(
            hscroll().padding(Insets { bottom: 8.0, ..Insets::ZERO }).child(
                column()
                    .width(LABELS + weeks as f32 * PITCH + 4.0)
                    .shrink(0)
                    .child(stack().height(MONTH_ROW).children(months))
                    .child(
                        row()
                            .child(
                                column()
                                    .width(LABELS - 2.0)
                                    .padding(Insets { top: 2.0, ..Insets::ZERO })
                                    .gap(PITCH - CELL)
                                    .children(weekdays),
                            )
                            .child(squares),
                    ),
            ),
        )
        .child(
            row()
                .gap(4)
                .align(Align::Center)
                .child(small(&note, look.muted))
                .child(spacer())
                .child(small("Less", look.muted))
                .children(legend)
                .child(small("More", look.muted)),
        )
}

pub fn made_up_days(last: Date, count: usize, seed: u32) -> Vec<Contribution> {
    let mut state = seed | 1;
    let mut roll = |sides: u32| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state % sides
    };
    let day = |back: usize| {
        let date = last.plus_days(-(back as i64));
        let weekend = matches!(date.weekday(), 0 | 6);
        let count = match roll(100) {
            0..=1 => 70 + roll(24),
            2..=5 => 46 + roll(20),
            6..=13 => 24 + roll(20),
            14..=62 if weekend => 0,
            14..=30 => 0,
            _ => 4 + roll(18),
        };
        Contribution { date, count }
    };
    (0..count).rev().map(day).collect()
}

#[cfg(test)]
mod tests {
    use super::{level, made_up_days, month_labels};
    use guipui_widgets::dates::Date;

    #[test]
    fn every_level_is_reached_and_nothing_stays_at_the_bottom() {
        assert_eq!([0, 1, 25, 26, 50, 75, 76, 100].map(|count| level(count, 100)), [0, 1, 1, 2, 2, 3, 4, 4]);
        assert_eq!(level(1, 1), 4);
    }

    #[test]
    fn a_month_that_has_only_just_started_makes_way() {
        let labels = month_labels(Date::new(2024, 12, 29).unwrap(), 60);
        assert_eq!(labels, [(1, "Jan"), (5, "Feb")]);
    }

    #[test]
    fn made_up_days_run_up_to_the_last_with_none_missing() {
        let days = made_up_days(Date::new(2024, 12, 20).unwrap(), 366, 7);
        assert_eq!(days.last().unwrap().date, Date::new(2024, 12, 20).unwrap());
        assert!(days.windows(2).all(|pair| pair[0].date.plus_days(1) == pair[1].date));
        assert_eq!(days, made_up_days(Date::new(2024, 12, 20).unwrap(), 366, 7));
    }
}
