//! Where the time goes, a frame at a time: events, each component's rendering, layout, painted pictures and drawing.
//! One recording covers everything on a thread, and costs next to nothing while it's off. What the GPU does afterwards
//! isn't seen.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fmt::Write;

use web_time::Instant;

const KEPT: usize = 240;
pub const BUDGET: f32 = 1000.0 / 60.0;
const AT_REST: f32 = 100.0;
const SLOWEST: usize = 3;
const OUTLINE_LINES: usize = 30;
const TABLE_LINES: usize = 25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Event,
    Render,
    Layout,
    List,
    Paint,
    Draw,
    Wait,
}

impl Phase {
    pub const WORK: [Phase; 6] = [Phase::Event, Phase::Render, Phase::Layout, Phase::List, Phase::Paint, Phase::Draw];

    pub fn title(self) -> &'static str {
        match self {
            Phase::Event => "events",
            Phase::Render => "render",
            Phase::Layout => "layout",
            Phase::List => "display list",
            Phase::Paint => "paint",
            Phase::Draw => "draw",
            Phase::Wait => "wait",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub phase: Phase,
    pub name: Cow<'static, str>,
    pub why: Option<&'static str>,
    pub start: f64,
    pub length: f32,
    pub own: f32,
    pub depth: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub number: u64,
    pub work: f32,
    pub gap: Option<f32>,
    pub spans: Vec<Span>,
}

impl Frame {
    pub fn spent(&self, phase: Phase) -> f32 {
        self.spans.iter().filter(|span| span.phase == phase).fold(0.0, |spent, span| spent + span.own)
    }
}

struct Recorder {
    since: Instant,
    spans: Vec<Span>,
    open: Vec<(usize, f32)>,
    frames: VecDeque<Frame>,
    number: u64,
    ended: Option<f64>,
    paused: bool,
    skipping: bool,
}

impl Recorder {
    fn now(&self) -> f64 {
        self.since.elapsed().as_secs_f64() * 1000.0
    }
}

thread_local! {
    static RECORDER: RefCell<Option<Recorder>> = const { RefCell::new(None) };
}

fn with<Answer>(ask: impl FnOnce(&mut Recorder) -> Answer) -> Option<Answer> {
    RECORDER.with(|recorder| recorder.try_borrow_mut().ok()?.as_mut().map(ask))
}

pub fn start() {
    RECORDER.set(Some(Recorder {
        since: Instant::now(),
        spans: Vec::new(),
        open: Vec::new(),
        frames: VecDeque::new(),
        number: 0,
        ended: None,
        paused: false,
        skipping: false,
    }));
}

pub fn stop() {
    RECORDER.set(None);
}

pub fn is_on() -> bool {
    with(|_| ()).is_some()
}

pub fn set_paused(paused: bool) {
    with(|recorder| recorder.paused = paused);
}

pub fn is_paused() -> bool {
    with(|recorder| recorder.paused) == Some(true)
}

pub(crate) fn skip_frame() {
    with(|recorder| recorder.skipping = true);
}

#[must_use = "it stops timing when it's dropped"]
pub struct Timing {
    place: Option<usize>,
    quiet: bool,
}

pub fn time(phase: Phase, name: &'static str) -> Timing {
    time_named(phase, || Cow::Borrowed(name))
}

pub fn time_named(phase: Phase, name: impl FnOnce() -> Cow<'static, str>) -> Timing {
    let place = with(|recorder| {
        if recorder.paused {
            return None;
        }
        let place = recorder.spans.len();
        let depth = recorder.open.len();
        let start = recorder.now();
        recorder.spans.push(Span { phase, name: name(), why: None, start, length: 0.0, own: 0.0, depth });
        recorder.open.push((place, 0.0));
        Some(place)
    });
    Timing { place: place.flatten(), quiet: false }
}

impl Timing {
    pub(crate) fn rendered(&mut self, why: Option<&'static str>) {
        self.quiet = why.is_none();
        if let Some(place) = self.place {
            with(|recorder| recorder.spans.get_mut(place).map(|span| span.why = why));
        }
    }
}

impl Drop for Timing {
    fn drop(&mut self) {
        let Some(place) = self.place else { return };
        with(|recorder| {
            // The recording may have been started again since.
            if recorder.open.last().map(|(open, _)| *open) != Some(place) {
                return;
            }
            let inside = recorder.open.pop().map_or(0.0, |(_, inside)| inside);
            if self.quiet && recorder.spans.len() == place + 1 {
                recorder.spans.pop();
                return;
            }
            let now = recorder.now();
            let span = &mut recorder.spans[place];
            span.length = (now - span.start) as f32;
            span.own = (span.length - inside).max(0.0);
            let length = span.length;
            if let Some((_, outside)) = recorder.open.last_mut() {
                *outside += length;
            }
        });
    }
}

pub fn end_frame() {
    with(|recorder| {
        let now = recorder.now();
        let gap = recorder.ended.replace(now).map(|ended| (now - ended) as f32);
        let spans = std::mem::take(&mut recorder.spans);
        recorder.open.clear();
        let skipped = std::mem::take(&mut recorder.skipping);
        if spans.is_empty() || recorder.paused || skipped {
            return;
        }
        recorder.number += 1;
        let work = spans.iter().filter(|span| span.phase != Phase::Wait).map(|span| span.own).sum();
        recorder.frames.push_back(Frame { number: recorder.number, work, gap, spans });
        if recorder.frames.len() > KEPT {
            recorder.frames.pop_front();
        }
    });
}

pub fn report() -> Option<Report> {
    with(|recorder| Report { frames: recorder.frames.iter().cloned().collect() })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    pub name: String,
    pub times: usize,
    pub own: f32,
    pub worst: f32,
    pub whole: f32,
    pub why: [usize; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub frames: Vec<Frame>,
}

fn at_part(sorted: &[f32], part: f32) -> f32 {
    let last = sorted.len().saturating_sub(1);
    sorted.get((last as f32 * part).round() as usize).copied().unwrap_or(0.0)
}

fn sorted(amounts: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut amounts: Vec<f32> = amounts.collect();
    amounts.sort_by(f32::total_cmp);
    amounts
}

const REASONS: [&str; 3] = ["new", "props", "state"];

impl Report {
    pub fn work(&self) -> [f32; 3] {
        let work = sorted(self.frames.iter().map(|frame| frame.work));
        [0.5, 0.95, 1.0].map(|part| at_part(&work, part))
    }

    pub fn slowest(&self) -> Option<&Frame> {
        self.frames.iter().max_by(|first, second| first.work.total_cmp(&second.work))
    }

    pub fn tallies(&self, phase: Phase) -> Vec<Tally> {
        let mut tallies: HashMap<&str, Tally> = HashMap::new();
        let spans = self.frames.iter().flat_map(|frame| &frame.spans);
        for span in spans.filter(|span| span.phase == phase && (phase != Phase::Render || span.why.is_some())) {
            let tally = tallies.entry(&span.name).or_default();
            tally.times += 1;
            tally.own += span.own;
            tally.whole += span.length;
            tally.worst = tally.worst.max(span.own);
            if let Some(reason) = REASONS.iter().position(|reason| Some(*reason) == span.why) {
                tally.why[reason] += 1;
            }
        }
        let mut tallies: Vec<Tally> =
            tallies.into_iter().map(|(name, tally)| Tally { name: name.to_owned(), ..tally }).collect();
        tallies.sort_by(|first, second| second.own.total_cmp(&first.own).then_with(|| first.name.cmp(&second.name)));
        tallies
    }

    pub fn text(&self) -> String {
        let mut words = String::new();
        self.write(&mut words).ok();
        words
    }

    fn write(&self, words: &mut String) -> std::fmt::Result {
        let build = if cfg!(debug_assertions) { "debug" } else { "release" };
        writeln!(words, "guipui profile: the latest {} frames, {build} build, all times in ms", self.frames.len())?;
        if self.frames.is_empty() {
            return writeln!(words, "nothing was drawn");
        }
        let [median, most, worst] = self.work();
        let over = self.frames.iter().filter(|frame| frame.work > BUDGET).count();
        writeln!(words, "work a frame: median {median:.2}, 95th {most:.2}, worst {worst:.2}, over 16.7: {over}")?;
        let gaps = sorted(self.frames.iter().filter_map(|frame| frame.gap).filter(|gap| *gap < AT_REST));
        if !gaps.is_empty() {
            let [median, most, worst] = [0.5, 0.95, 1.0].map(|part| at_part(&gaps, part));
            writeln!(words, "between frames in motion: median {median:.1}, 95th {most:.1}, worst {worst:.1}")?;
        }
        writeln!(words, "the GPU's own time isn't in this; long gaps with little work point to it")?;
        writeln!(words, "\nphase: mean, worst")?;
        for phase in Phase::WORK {
            let spent = sorted(self.frames.iter().map(|frame| frame.spent(phase)));
            let mean = spent.iter().sum::<f32>() / spent.len() as f32;
            writeln!(words, "{}: {mean:.2}, {:.2}", phase.title(), at_part(&spent, 1.0))?;
        }
        let components = self.tallies(Phase::Render);
        if !components.is_empty() {
            writeln!(words, "\ncomponent: renders (why), own total, own worst, total with children")?;
            for tally in components.iter().take(TABLE_LINES) {
                let why = REASONS.iter().zip(tally.why).filter(|(_, times)| *times > 0);
                let why: Vec<String> = why.map(|(reason, times)| format!("{reason} {times}")).collect();
                let Tally { name, times, own, worst, whole, .. } = tally;
                writeln!(words, "{name}: {times} ({}), {own:.2}, {worst:.2}, {whole:.2}", why.join(", "))?;
            }
            if components.len() > TABLE_LINES {
                writeln!(words, "and {} more", components.len() - TABLE_LINES)?;
            }
        }
        let pictures = self.tallies(Phase::Paint);
        if !pictures.is_empty() {
            writeln!(words, "\npainted picture: times, total, worst")?;
            for Tally { name, times, own, worst, .. } in pictures.iter().take(TABLE_LINES) {
                writeln!(words, "{name}: {times}, {own:.2}, {worst:.2}")?;
            }
        }
        let mut slowest: Vec<&Frame> = self.frames.iter().collect();
        slowest.sort_by(|first, second| second.work.total_cmp(&first.work));
        writeln!(words, "\nslowest frames, as phase name: time with what's inside, own time")?;
        for frame in slowest.into_iter().take(SLOWEST) {
            writeln!(words, "frame {}: {:.2}", frame.number, frame.work)?;
            outline(frame, words)?;
        }
        Ok(())
    }
}

fn outline(frame: &Frame, words: &mut String) -> std::fmt::Result {
    let least = frame.work * 0.01;
    let mut lines: Vec<(Span, usize)> = Vec::new();
    for span in frame.spans.iter().filter(|span| span.length >= least) {
        match lines.last_mut() {
            Some((last, times)) if (last.depth, &last.name, last.phase) == (span.depth, &span.name, span.phase) => {
                last.length += span.length;
                last.own += span.own;
                *times += 1;
            }
            _ => lines.push((span.clone(), 1)),
        }
    }
    for (span, times) in lines.iter().take(OUTLINE_LINES) {
        let Span { phase, name, why, length, own, depth, .. } = span;
        let why = why.map(|why| format!(" ({why})")).unwrap_or_default();
        let times = if *times > 1 { format!(" x{times}") } else { String::new() };
        let inset = "  ".repeat(depth + 1);
        let title = if name == phase.title() { String::new() } else { format!("{} ", phase.title()) };
        writeln!(words, "{inset}{title}{name}{why}{times}: {length:.2}, {own:.2}")?;
    }
    if lines.len() > OUTLINE_LINES {
        writeln!(words, "  and {} shorter lines", lines.len() - OUTLINE_LINES)?;
    }
    Ok(())
}

pub(crate) fn component_name(props: &'static str) -> Cow<'static, str> {
    let plain = props.split('<').next().unwrap_or(props);
    let last = plain.rsplit("::").next().unwrap_or(plain);
    let named = last.strip_suffix("Props").unwrap_or(last);
    Cow::Borrowed(if named.is_empty() || named == "()" { "component" } else { named })
}

#[cfg(test)]
mod tests {
    use super::component_name;

    #[test]
    fn components_are_named_after_their_props() {
        assert_eq!(component_name("app::kit::TabBarProps<app::Msg>"), "TabBar");
        assert_eq!((component_name("()"), component_name("app::Row")), ("component".into(), "Row".into()));
    }
}
