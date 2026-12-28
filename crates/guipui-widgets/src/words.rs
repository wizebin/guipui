//! What the widgets say, to change or translate.

use std::borrow::Cow;
use std::sync::Arc;

use guipui::component::Cx;

type Phrase = Cow<'static, str>;

/// What the controls say of their own accord. `.provide(Words { .. })` around an interface gives it another language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub commands: Phrase,
    pub find_a_command: Phrase,
    pub no_such_command: Phrase,
    pub menus: Phrase,
    pub pick_a_value: Phrase,
    pub press_the_keys: Phrase,
    pub no_shortcut: Phrase,
    pub how_to_choose_a_shortcut: Phrase,
    pub reset: Phrase,
    /// `{}` is what's reset.
    pub reset_named: Phrase,
    /// The first `{}` is the shortcut, and the second what uses it.
    pub shortcut_is_taken: Phrase,
    pub take_the_shortcut: Phrase,
    pub cancel: Phrase,
    pub close: Phrase,
    /// `{}` is what's closed.
    pub close_named: Phrase,
    pub resize: Phrase,
    pub split_left: Phrase,
    pub split_right: Phrase,
    pub split_up: Phrase,
    pub split_down: Phrase,
    /// `{}` is the panel it joins.
    pub join_named: Phrase,
    pub join_the_others: Phrase,
    pub text_style: Phrase,
    pub bold: Phrase,
    pub italic: Phrase,
    pub underline: Phrase,
    pub strike: Phrase,
    pub plain: Phrase,
    pub hue: Phrase,
    pub saturation_and_brightness: Phrase,
    pub color_code: Phrase,
    /// Said of a row that can be put in another place.
    pub alt_arrows_move_it: Phrase,
    /// What a table is sorted by, from the least.
    pub ascending: Phrase,
    pub descending: Phrase,
    pub choose_a_date: Phrase,
    pub month_before: Phrase,
    pub month_after: Phrase,
    pub today: Phrase,
    pub nothing_picked: Phrase,
    /// `{}` is the day the arrows are on.
    pub arrows_choose_a_day: Phrase,
    pub months: [Phrase; 12],
    /// From Sunday.
    pub weekdays: [Phrase; 7],
    pub month_year: Phrase,
    /// The month is its first three letters.
    pub day_month_year: Phrase,
    pub weekday_day_month_year: Phrase,
}

impl Default for Words {
    fn default() -> Words {
        Words {
            commands: "Commands".into(),
            find_a_command: "Find a command".into(),
            no_such_command: "Nothing by that name".into(),
            menus: "Menus".into(),
            pick_a_value: "Pick a value".into(),
            press_the_keys: "Press the keys".into(),
            no_shortcut: "None".into(),
            how_to_choose_a_shortcut: "Escape leaves it as it was, and Backspace takes it away".into(),
            reset: "Reset".into(),
            reset_named: "Reset {}".into(),
            shortcut_is_taken: "{} is used by {}".into(),
            take_the_shortcut: "Use it here".into(),
            cancel: "Cancel".into(),
            close: "Close".into(),
            close_named: "Close {}".into(),
            resize: "Resize".into(),
            split_left: "Split left".into(),
            split_right: "Split right".into(),
            split_up: "Split up".into(),
            split_down: "Split down".into(),
            join_named: "Join {}".into(),
            join_the_others: "Join the others".into(),
            text_style: "Text style".into(),
            bold: "Bold".into(),
            italic: "Italic".into(),
            underline: "Underline".into(),
            strike: "Strike out".into(),
            plain: "Plain".into(),
            hue: "Hue".into(),
            saturation_and_brightness: "Saturation and brightness".into(),
            color_code: "Hex code".into(),
            alt_arrows_move_it: "Alt and the arrows move it".into(),
            ascending: "Sorted upwards".into(),
            descending: "Sorted downwards".into(),
            choose_a_date: "Choose a date".into(),
            month_before: "Month before".into(),
            month_after: "Month after".into(),
            today: "Today".into(),
            nothing_picked: "Nothing picked".into(),
            arrows_choose_a_day: "{}, arrows choose a day".into(),
            months: [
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
            ]
            .map(Phrase::from),
            weekdays: ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"].map(Phrase::from),
            month_year: "{} {}".into(),
            day_month_year: "{} {} {}".into(),
            weekday_day_month_year: "{}, {} {} {}".into(),
        }
    }
}

pub fn words(cx: &mut Cx) -> Arc<Words> {
    cx.context::<Words>().unwrap_or_default()
}

pub(crate) fn filled(phrase: &str, names: &[&str]) -> String {
    let mut parts = phrase.split("{}");
    let mut words = parts.next().unwrap_or_default().to_owned();
    for (place, part) in parts.enumerate() {
        words.push_str(names.get(place).copied().unwrap_or_default());
        words.push_str(part);
    }
    words
}
