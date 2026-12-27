use guipui::access::Role;
use guipui::element::{Element, column, row, spacer, text};
use guipui::paint::{Border, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_widgets::controls::{Tone, button, field, switch};
use guipui_widgets::dialog::dialog;

use crate::app::{App, CanvasForm, Dialog, Msg, PERCENTS, Paper, Then};
use crate::document::{Anchor, LARGEST_SIDE};
use crate::export::{Kind, exported_size};
use crate::platform::{BROWSER, KINDS};
use crate::view::THEME;
use crate::view::controls::caption;

const PRESETS: [(&str, u32, u32); 4] =
    [("HD", 1280, 720), ("Full HD", 1920, 1080), ("Square", 1080, 1080), ("Tall", 1080, 1920)];

fn words(said: impl Into<String>) -> Element<Msg> {
    text(said).font_size(13).color(THEME.muted)
}

fn answers(buttons: Vec<Element<Msg>>) -> Element<Msg> {
    row().width(Length::Fill(1.0)).gap(8).child(spacer()).children(buttons)
}

fn cancel() -> Element<Msg> {
    button(&THEME, "Cancel", Tone::Plain).key("cancel").on_press(Msg::CloseDialog)
}

fn choice(label: &str, about: Option<String>, chosen: bool, message: Msg) -> Element<Msg> {
    let (width, edge) = if chosen { (2.0, THEME.accent) } else { (1.0, THEME.line) };
    let face = if chosen { THEME.accent.with_alpha(0.2) } else { THEME.raised };
    let border = Border { width, colors: Sides::all(edge) };
    column()
        .width(Length::Fill(1.0))
        .pad_xy(10, 8)
        .gap(2)
        .justify(Justify::Center)
        .align(Align::Center)
        .paint(Paint { background: Some(face), border: Some(border), radius: THEME.radius, ..Paint::default() })
        .hovered(|paint| Paint { background: Some(THEME.line), ..paint })
        .focused(|paint| THEME.focused(paint))
        .cursor(Cursor::Pointer)
        .role(Role::Button)
        .label(label)
        .selected(chosen)
        .on_press(message)
        .child(text(label).font_size(13).color(THEME.text))
        .child(about.map(caption))
}

fn choices(label: &str, each: Vec<Element<Msg>>) -> Element<Msg> {
    column()
        .gap(6)
        .role(Role::Group)
        .label(label)
        .child(caption(label))
        .child(row().width(Length::Fill(1.0)).gap(8).children(each))
}

fn side(form: &CanvasForm, label: &'static str, typed: &str, put: fn(&mut CanvasForm, String)) -> Element<Msg> {
    let form = form.clone();
    column().width(Length::Fill(1.0)).gap(6).child(caption(label)).child(
        field(&THEME, typed)
            .key(label)
            .label(label)
            .width(Length::Fill(1.0))
            .on_change(move |text: &str| {
                let mut form = form.clone();
                put(&mut form, text.chars().filter(char::is_ascii_digit).take(4).collect());
                Msg::Form(form)
            })
            .on_submit(Msg::FormDone),
    )
}

fn canvas_form(form: &CanvasForm) -> Element<Msg> {
    let size = form.size();
    let presets = PRESETS.into_iter().map(|(name, width, height)| {
        let chosen = size.is_some_and(|size| (size.width, size.height) == (width, height));
        let form = CanvasForm { width: width.to_string(), height: height.to_string(), ..form.clone() };
        choice(name, Some(format!("{width} x {height}")), chosen, Msg::Form(form))
    });
    let paper = |label: &str, paper: Paper| {
        choice(label, None, form.paper == paper, Msg::Form(CanvasForm { paper, ..form.clone() }))
    };
    let kept = form.kept.map(|color| paper("As it is", Paper::Kept(color)));
    let plain = [("White", Paper::White), ("Black", Paper::Black), ("Pen colour", Paper::Current)];
    let papers = kept.into_iter().chain(plain.map(|(label, kind)| paper(label, kind))).collect();
    let anchor = |label: &str, anchor: Anchor| {
        choice(label, None, form.anchor == anchor, Msg::Form(CanvasForm { anchor, ..form.clone() }))
    };
    let anchors = vec![anchor("In the middle", Anchor::Middle), anchor("At the top left", Anchor::TopLeft)];
    let clear = CanvasForm { transparent: !form.transparent, ..form.clone() };
    let done = button(&THEME, if form.kept.is_none() { "Create" } else { "Change" }, Tone::Primary).key("form-done");
    let done = match size {
        Some(_) => done.on_press(Msg::FormDone),
        None => done.disabled(true),
    };
    let title = if form.kept.is_none() { "New animation" } else { "Canvas" };
    let sizes = row()
        .width(Length::Fill(1.0))
        .gap(8)
        .child(side(form, "Width", &form.width, |form, text| form.width = text))
        .child(side(form, "Height", &form.height, |form, text| form.height = text));
    let limits = size.is_none().then(|| caption(format!("Each side can be from 1 to {LARGEST_SIDE} pixels.")));
    let mut body = vec![choices("Size in pixels", presets.collect()), sizes];
    body.extend(limits);
    body.push(choices("Paper", papers));
    body.push(switch(&THEME, form.transparent, "See-through paper in GIFs").on_press(Msg::Form(clear)));
    body.extend(form.kept.map(|_| choices("Keep the drawings", anchors)));
    body.push(answers(vec![cancel(), done]));
    dialog(&THEME, title, body, Msg::CloseDialog)
}

fn export(app: &App, kind: Kind, percent: u32) -> Element<Msg> {
    let document = &app.document;
    let kinds = KINDS.iter().copied().map(|each| {
        choice(each.name(), Some(format!(".{}", each.extension())), each == kind, Msg::ExportAs { kind: each, percent })
    });
    let sizes = PERCENTS.into_iter().map(|each| {
        let (width, height) = exported_size(document, kind, each);
        let about = format!("{width} x {height}");
        choice(&format!("{each}%"), Some(about), each == percent, Msg::ExportAs { kind, percent: each })
    });
    let seconds = document.ticks() as f64 / f64::from(document.rate);
    let about = format!("{} frames at {} fps, {seconds:.1} seconds", document.frames.len(), document.rate);
    let mut body = Vec::new();
    if KINDS.len() > 1 {
        body.push(choices("Kind", kinds.collect()));
    }
    body.extend([
        choices("Size", sizes.collect()),
        words(about),
        answers(vec![
            cancel(),
            button(&THEME, if BROWSER { "Download" } else { "Choose where..." }, Tone::Primary)
                .key("export-done")
                .autofocus()
                .on_press(Msg::ExportChosen),
        ]),
    ]);
    let title = if KINDS.len() > 1 { "Export".to_owned() } else { format!("Export {}", kind.name()) };
    dialog(&THEME, title, body, Msg::CloseDialog)
}

fn exporting(kind: Kind, share: f32) -> Element<Msg> {
    let part = |weight: f32| row().expand(weight.max(1.0e-4)).height(8);
    let bar = row()
        .width(Length::Fill(1.0))
        .radius(4)
        .background(THEME.line)
        .role(Role::Slider)
        .label("Progress")
        .value(share)
        .child(part(share).radius(4).background(THEME.accent))
        .child(part(1.0 - share));
    let body = vec![
        bar,
        words(format!("{:.0}%", share * 100.0)),
        answers(vec![button(&THEME, "Stop", Tone::Plain).key("export-stop").autofocus().on_press(Msg::ExportStop)]),
    ];
    dialog(&THEME, format!("Exporting {}", kind.name()), body, Msg::CloseDialog)
}

fn unsaved(app: &App, then: &Then) -> Element<Msg> {
    let losing = match then {
        Then::Close => "Closing the window",
        Then::New => "Starting a new one",
        Then::Open | Then::OpenFile(_) => "Opening another",
    };
    let body = vec![
        words(format!("{losing} loses what's changed since it was last saved.")),
        answers(vec![
            button(&THEME, "Don't save", Tone::Danger).key("discard").on_press(Msg::Discard),
            cancel(),
            button(&THEME, "Save", Tone::Primary).key("save-first").autofocus().on_press(Msg::SaveFirst),
        ]),
    ];
    dialog(&THEME, format!("Save {}?", app.name()), body, Msg::CloseDialog)
}

fn problem(title: &str, detail: &str) -> Element<Msg> {
    let body = vec![
        words(detail).selectable(),
        answers(vec![button(&THEME, "OK", Tone::Primary).key("ok").autofocus().on_press(Msg::CloseDialog)]),
    ];
    dialog(&THEME, title, body, Msg::CloseDialog)
}

pub fn dialogs(app: &App) -> Option<Element<Msg>> {
    Some(match app.dialog.as_ref()? {
        Dialog::Canvas(form) => canvas_form(form),
        Dialog::Export { kind, percent } => export(app, *kind, *percent),
        Dialog::Exporting { kind, watch } => exporting(*kind, watch.progress()),
        Dialog::Unsaved(then) => unsaved(app, then),
        Dialog::Problem { title, detail } => problem(title, detail),
    })
}
