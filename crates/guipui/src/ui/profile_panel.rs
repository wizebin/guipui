//! The profiler over the application: a bar for each frame, what one of them was spent on, and the costliest
//! components. It's drawn straight into the display list, so it isn't among what it measures, all but its drawing.

use crate::element::{TextContent, Truncate};
use crate::event::{Event, Response};
use crate::geometry::Rect;
use crate::paint::display::DrawCommand;
use crate::paint::{Border, Color, Corners, Sides};
use crate::profile::{self, BUDGET, Frame, Phase, Report, Span};
use crate::style::TextAlign;
use crate::ui::Ui;

const BACK: Color = Color::hex(0x19_1919);
const RAISED: Color = Color::hex(0x2b_2b2b);
const LINE: Color = Color::hex(0x3d_3d3d);
const INK: Color = Color::hex(0xef_efef);
const FAINT: Color = Color::hex(0x9c_9c9c);
const HEIGHT: f32 = 320.0;
const PAD: f32 = 12.0;
const SMALL: f32 = 11.0;
const HEADER: f32 = 30.0;
const GRAPH: f32 = 60.0;
const ROW: f32 = 16.0;
const ABREAST: f32 = 760.0;
const TALLEST: f32 = 20.0;
const BARS: f32 = 240.0;

fn color(phase: Phase) -> Color {
    match phase {
        Phase::Event => Color::hex(0x33_8ced),
        Phase::Render => Color::hex(0xe7_6624),
        Phase::Layout => Color::hex(0x00_a888),
        Phase::List => Color::hex(0xd2_8e05),
        Phase::Paint => Color::hex(0xe2_4d8b),
        Phase::Draw => Color::hex(0x0a_ac23),
        Phase::Wait => Color::hex(0x5c_5c5c),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Press {
    Pause,
    Clear,
    Copy,
    Close,
    Frame(u64),
}

#[derive(Default)]
pub(super) struct Panel {
    chosen: Option<u64>,
    copied: bool,
    presses: Vec<(Rect, Press)>,
}

fn filled(rect: Rect, fill: Color, radius: f32) -> DrawCommand {
    DrawCommand::Rect { rect, fill, radius: Corners::all(radius), border: None }
}

fn words(text: impl Into<String>, weight: u16, align: TextAlign) -> TextContent {
    TextContent { size: SMALL, weight, align, truncate: Truncate::End, ..TextContent::new(text.into()) }
}

fn say(rect: Rect, text: impl Into<String>, color: Color, align: TextAlign) -> DrawCommand {
    let down = ((rect.height - SMALL * 1.2) * 0.5).max(0.0);
    DrawCommand::Text { rect: Rect { y: rect.y + down, ..rect }, content: words(text, 400, align), color, part: None }
}

fn laid_along(frame: &Frame) -> Vec<(f32, &Span)> {
    let mut placed = Vec::new();
    let (mut along, mut shift) = (0.0, 0.0);
    for span in &frame.spans {
        if span.depth == 0 {
            shift = along - span.start;
            along += f64::from(span.length);
        }
        placed.push(((span.start + shift) as f32, span));
    }
    placed
}

impl<M: Clone + 'static> Ui<M> {
    pub fn set_profiling(&mut self, on: bool) {
        self.profile_panel = on.then(Panel::default);
        if on {
            profile::start()
        } else {
            profile::stop()
        }
        self.undrawn = true;
    }

    pub fn profiling(&self) -> bool {
        self.profile_panel.is_some()
    }

    fn panel_rect(&self) -> Rect {
        let narrow = self.size.width < ABREAST;
        let height = HEIGHT.max(if narrow { 400.0 } else { 0.0 }).min(self.size.height * 0.6);
        Rect::new(0.0, self.size.height - height, self.size.width, height)
    }

    pub(super) fn panel_event(&mut self, event: &Event) -> Option<Response<M>> {
        self.profile_panel.as_ref()?;
        let over = self.panel_rect();
        let position = match event {
            Event::PointerDown { position, .. }
            | Event::PointerMove { position, .. }
            | Event::Scroll { position, .. }
            | Event::Notch { position, .. }
            | Event::Secondary { position } => *position,
            _ => return None,
        };
        // A drag that began in the application goes on being its own.
        if !over.contains(position) || !self.presses.is_empty() {
            return None;
        }
        self.pointer_at = Some(position);
        self.undrawn = true;
        profile::skip_frame();
        if let Event::PointerDown { .. } = event {
            let panel = self.profile_panel.as_ref()?;
            let pressed = panel.presses.iter().find(|(rect, _)| rect.contains(position)).map(|(_, press)| *press);
            self.press_panel(pressed);
        }
        Some(Response::consumed())
    }

    fn press_panel(&mut self, pressed: Option<Press>) {
        match pressed {
            Some(Press::Pause) => profile::set_paused(!profile::is_paused()),
            Some(Press::Clear) => {
                profile::start();
                self.profile_panel = Some(Panel::default());
            }
            Some(Press::Copy) => {
                let text = profile::report().map(|report| report.text()).unwrap_or_default();
                self.platform.write_clipboard(&text);
                if let Some(panel) = &mut self.profile_panel {
                    panel.copied = true;
                }
            }
            Some(Press::Close) => self.set_profiling(false),
            Some(Press::Frame(number)) => {
                profile::set_paused(true);
                if let Some(panel) = &mut self.profile_panel {
                    panel.chosen = Some(number);
                }
            }
            None => {}
        }
    }

    pub(super) fn drawn_panel(&mut self) -> Vec<DrawCommand> {
        let Some(mut panel) = self.profile_panel.take() else { return Vec::new() };
        let report = profile::report().unwrap_or(Report { frames: Vec::new() });
        let over = self.panel_rect();
        let mut commands = vec![
            DrawCommand::PushClip(over),
            filled(over, BACK, 0.0),
            filled(Rect::new(over.x, over.y, over.width, 1.0), LINE, 0.0),
        ];
        panel.presses.clear();
        let inner = Rect::new(over.x + PAD, over.y, over.width - PAD * 2.0, over.height);
        self.panel_header(&report, inner, &mut panel, &mut commands);
        let graph = Rect::new(inner.x, inner.y + HEADER, inner.width, GRAPH);
        let shown = panel.chosen.and_then(|chosen| report.frames.iter().find(|frame| frame.number == chosen));
        let shown = shown.or(report.slowest());
        self.panel_graph(&report, shown.map(|frame| frame.number), graph, &mut panel, &mut commands);
        self.panel_legend(Rect::new(inner.x, graph.bottom() + 4.0, inner.width, ROW), &mut commands);
        let top = graph.bottom() + ROW + 12.0;
        let rest = Rect::new(inner.x, top, inner.width, over.bottom() - top - 6.0);
        let (flame, table) = if inner.width + PAD * 2.0 >= ABREAST {
            let wide = (rest.width * 0.58).floor();
            (Rect { width: wide, ..rest }, Rect { x: rest.x + wide + 20.0, width: rest.width - wide - 20.0, ..rest })
        } else {
            let tall = (rest.height * 0.55).floor();
            (Rect { height: tall, ..rest }, Rect { y: rest.y + tall, height: rest.height - tall, ..rest })
        };
        if let Some(frame) = shown {
            self.panel_flame(frame, panel.chosen.is_none(), flame, &mut commands);
        }
        panel_table(&report, table, &mut commands);
        commands.push(DrawCommand::PopClip);
        self.profile_panel = Some(panel);
        commands
    }

    fn panel_header(&self, report: &Report, inner: Rect, panel: &mut Panel, commands: &mut Vec<DrawCommand>) {
        let mut right = inner.right();
        let pause = if profile::is_paused() { "Resume" } else { "Pause" };
        let copy = if panel.copied { "Copied" } else { "Copy as text" };
        for (title, press) in
            [("Close", Press::Close), ("Clear", Press::Clear), (copy, Press::Copy), (pause, Press::Pause)]
        {
            let wide = self.measure.measure(&words(title, 400, TextAlign::Start), f32::INFINITY).width + 16.0;
            let rect = Rect::new(right - wide, inner.y + 5.0, wide, HEADER - 9.0);
            let lit = self.pointer_at.is_some_and(|at| rect.contains(at));
            commands.push(filled(rect, if lit { LINE } else { RAISED }, 4.0));
            commands.push(say(rect, title, INK, TextAlign::Center));
            panel.presses.push((rect, press));
            right = rect.x - 6.0;
        }
        let [median, most, worst] = report.work();
        let summary = match report.frames.len() {
            0 => "Nothing drawn yet".to_owned(),
            count => format!("{median:.1} ms median, {most:.1} ms 95th, {worst:.1} ms worst of {count} frames"),
        };
        commands.push(say(Rect::new(inner.x, inner.y, right - inner.x, HEADER), summary, INK, TextAlign::Start));
    }

    fn panel_graph(
        &self,
        report: &Report,
        shown: Option<u64>,
        area: Rect,
        panel: &mut Panel,
        commands: &mut Vec<DrawCommand>,
    ) {
        let pitch = area.width / BARS;
        let tallest = report.work()[2].max(TALLEST);
        let high = |milliseconds: f32| milliseconds / tallest * area.height;
        let first = BARS as usize - report.frames.len().min(BARS as usize);
        for (place, frame) in report.frames.iter().enumerate() {
            let slot = Rect::new(area.x + (first + place) as f32 * pitch, area.y, pitch, area.height);
            if shown == Some(frame.number) {
                commands.push(filled(slot, LINE, 0.0));
            }
            let mut bottom = area.bottom();
            for phase in Phase::WORK {
                let tall = high(frame.spent(phase));
                if tall > 0.2 {
                    bottom -= tall;
                    let wide = (pitch - 1.0).max(pitch * 0.7);
                    commands.push(filled(Rect::new(slot.x, bottom, wide, tall), color(phase), 0.0));
                }
            }
            panel.presses.push((slot, Press::Frame(frame.number)));
        }
        let budget = area.bottom() - high(BUDGET);
        commands.push(filled(Rect::new(area.x, budget, area.width, 1.0), FAINT.with_alpha(0.6), 0.0));
        let label = Rect::new(area.x, budget - ROW, 120.0, ROW);
        commands.push(say(label, "16.7 ms", FAINT, TextAlign::Start));
        commands.push(filled(Rect::new(area.x, area.bottom(), area.width, 1.0), LINE, 0.0));
    }

    fn panel_legend(&self, area: Rect, commands: &mut Vec<DrawCommand>) {
        let mut along = area.x;
        for phase in Phase::WORK {
            commands.push(filled(Rect::new(along, area.y + 4.0, 8.0, 8.0), color(phase), 2.0));
            let title = phase.title();
            let wide = self.measure.measure(&words(title, 400, TextAlign::Start), f32::INFINITY).width + 2.0;
            commands.push(say(Rect::new(along + 12.0, area.y, wide, ROW), title, FAINT, TextAlign::Start));
            along += wide + 24.0;
        }
    }

    fn panel_flame(&self, frame: &Frame, slowest: bool, area: Rect, commands: &mut Vec<DrawCommand>) {
        let placed = laid_along(frame);
        let whole: f32 = frame.spans.iter().filter(|span| span.depth == 0).map(|span| span.length).sum();
        let across = |milliseconds: f32| milliseconds / whole.max(0.001) * area.width;
        let top = area.y + ROW + 2.0;
        let mut under = None;
        commands.push(DrawCommand::PushClip(area));
        for (start, span) in placed {
            let rect = Rect::new(area.x + across(start), top + span.depth as f32 * ROW, across(span.length), ROW - 1.0);
            if rect.width < 0.4 || rect.bottom() > area.bottom() {
                continue;
            }
            let lit = self.pointer_at.is_some_and(|at| rect.contains(at));
            if lit {
                under = Some(span);
            }
            let edge = Border { width: 1.0, colors: Sides::all(if lit { INK } else { BACK }) };
            commands.push(DrawCommand::Rect {
                rect,
                fill: color(span.phase).mix(BACK, 0.45),
                radius: Corners::all(2.0),
                border: Some(edge),
            });
            if rect.width > 28.0 {
                let label = Rect::new(rect.x + 4.0, rect.y, rect.width - 6.0, rect.height);
                commands.push(say(label, span.name.to_string(), INK, TextAlign::Start));
            }
        }
        commands.push(DrawCommand::PopClip);
        let title = match under {
            Some(Span { name, length, own, why, .. }) => {
                let why = why.map(|why| format!(", rendered for its {why}").replace("its new", "the first time"));
                format!("{name}: {length:.2} ms, {own:.2} its own{}", why.unwrap_or_default())
            }
            None if slowest => format!("Frame {}, the slowest: {:.1} ms", frame.number, frame.work),
            None => format!("Frame {}: {:.1} ms", frame.number, frame.work),
        };
        commands.push(say(Rect { height: ROW, ..area }, title, INK, TextAlign::Start));
    }
}

fn panel_table(report: &Report, area: Rect, commands: &mut Vec<DrawCommand>) {
    let columns = [("Renders", 52.0), ("Total ms", 60.0), ("Worst ms", 60.0)];
    let mut line = |place: usize, name: &str, amounts: [String; 3], ink: Color| {
        let y = area.y + place as f32 * ROW;
        let mut right = area.right();
        for ((_, wide), amount) in columns.iter().zip(amounts).rev() {
            commands.push(say(Rect::new(right - wide, y, *wide, ROW), amount, ink, TextAlign::End));
            right -= wide;
        }
        commands.push(say(Rect::new(area.x, y, right - area.x, ROW), name, ink, TextAlign::Start));
    };
    line(0, "Component", columns.map(|(title, _)| title.to_owned()), FAINT);
    let fits = (area.height / ROW).floor().max(1.0) as usize - 1;
    for (place, tally) in report.tallies(Phase::Render).iter().take(fits).enumerate() {
        let amounts = [tally.times.to_string(), format!("{:.1}", tally.own), format!("{:.2}", tally.worst)];
        line(place + 1, &tally.name, amounts, INK);
    }
}

#[cfg(test)]
mod tests {
    use super::Press;
    use crate::element::{column, text};
    use crate::event::{Event, PointerId, PointerKind};
    use crate::geometry::{Point, Size};
    use crate::platform::MemoryClipboard;
    use crate::profile;
    use crate::ui::Ui;

    #[test]
    fn the_panel_takes_its_own_presses_and_leaves_the_rest() {
        let page = column().child(text("hello")).child(column().key("low").width(900).height(500).on_press(7));
        let mut ui: Ui<i32> = Ui::new(Size::new(900.0, 600.0), page);
        let clipboard = MemoryClipboard::default();
        ui.set_platform(clipboard.clone());
        ui.set_profiling(true);
        for _ in 0..3 {
            ui.display_list();
            profile::end_frame();
        }
        ui.display_list();
        let press = |ui: &mut Ui<i32>, press: Press| {
            let presses = &ui.profile_panel.as_ref().unwrap().presses;
            let position = presses.iter().find(|(_, other)| *other == press).unwrap().0.center();
            let pressed = Event::PointerDown { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse };
            assert_eq!(ui.handle(pressed).messages, []);
            ui.handle(Event::PointerUp { pointer: PointerId::MOUSE, position });
        };
        press(&mut ui, Press::Copy);
        assert!(ui.platform.read_clipboard().unwrap().starts_with("guipui profile: the latest 3 frames"));
        press(&mut ui, Press::Frame(2));
        assert!(profile::is_paused());
        assert_eq!(ui.click(Point::new(20.0, 200.0)).messages, [7]);
        press(&mut ui, Press::Close);
        assert!(!ui.profiling() && !profile::is_on());
        assert_eq!(ui.click(Point::new(20.0, 400.0)).messages, [7]);
    }
}
