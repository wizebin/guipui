use std::hint::black_box;
use std::time::{Duration, Instant};

use guipui::component::{Cx, component};
use guipui::element::{Element, column, grid, list, row, scroll, text};
use guipui::event::{Event, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::paint::Color;
use guipui::tracks::Tracks;
use guipui::ui::Ui;

const SURFACE: Size = Size::new(1280.0, 800.0);
const NODES_PER_ROW: usize = 6;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pick(usize),
}

fn table_row(index: usize) -> Element<Msg> {
    row()
        .key(format!("row-{index}"))
        .gap(8)
        .pad_xy(12, 6)
        .background(Color::hex(0x20_2030))
        .hovered(|paint| guipui::paint::Paint { background: Some(Color::hex(0x30_3050)), ..paint })
        .on_press(Msg::Pick(index))
        .child(text(format!("Creature {index}")).width(200))
        .child(text("Meadow").width(120))
        .child(text(format!("{}", index * 7 % 100)).width(60))
        .child(column().size(16, 16).background(Color::WHITE))
        .child(text("A longer line of words that describes the thing in the row").expand(1))
}

fn table(rows: usize) -> Element<Msg> {
    column()
        .size(SURFACE.width, SURFACE.height)
        .pad(16)
        .gap(12)
        .child(text("Menagerie").font_size(30))
        .child(scroll().key("table").expand(1).gap(2).children((0..rows).map(table_row)))
}

fn counter(cx: &mut Cx, index: &usize) -> Element<Msg> {
    let count = cx.state("count", || 0u32);
    row()
        .key(format!("counter-{index}"))
        .gap(8)
        .on_press(count.update(|count| *count += 1))
        .child(text(format!("Counter {index}")))
        .child(text(format!("{}", count.get())))
}

fn counters(rows: usize) -> Element<Msg> {
    column()
        .size(SURFACE.width, SURFACE.height)
        .child(scroll().key("table").expand(1).children((0..rows).map(|index| component(counter, index))))
}

fn virtual_table(rows: usize) -> Element<Msg> {
    column().size(SURFACE.width, SURFACE.height).child(list(rows, 30, table_row).key("table").expand(1))
}

fn time<State, Output>(mut setup: impl FnMut() -> State, mut work: impl FnMut(&mut State) -> Output) -> Duration {
    let budget = Duration::from_millis(300);
    let started = Instant::now();
    let mut samples = Vec::new();
    black_box(work(&mut setup()));
    while samples.len() < 5 || (started.elapsed() < budget && samples.len() < 200) {
        let mut state = setup();
        let before = Instant::now();
        let output = work(&mut state);
        samples.push(before.elapsed());
        black_box(output);
    }
    samples.sort();
    samples[samples.len() / 2]
}

fn report(name: &str, nodes: usize, taken: Duration) {
    let micros = taken.as_secs_f64() * 1e6;
    let each = taken.as_secs_f64() * 1e9 / nodes.max(1) as f64;
    println!("{name:<44} {nodes:>8} nodes {micros:>12.1} µs {each:>9.1} ns/node");
}

fn laid_out(root: Element<Msg>) -> Ui<Msg> {
    let mut ui = Ui::new(SURFACE, root);
    ui.layout();
    ui
}

fn announced(rows: usize) {
    let mut ui = laid_out(table(rows));
    let nodes = ui.layout().nodes.len();
    report("access tree, only when something listens", nodes, time(|| (), |()| ui.access_tree()));
    report("commands", nodes, time(|| (), |()| ui.commands()));
}

fn main() {
    let filter = std::env::args().skip(1).find(|argument| !argument.starts_with('-'));
    let wanted = |name: &str| filter.as_ref().is_none_or(|filter| name.contains(filter.as_str()));
    let middle = Point::new(SURFACE.width / 2.0, SURFACE.height / 2.0);

    for rows in [170, 1_700, 17_000] {
        let nodes = rows * NODES_PER_ROW;
        if wanted("build") {
            report("build the tree", nodes, time(|| (), |()| table(rows)));
        }
        if wanted("first") {
            report("first layout", nodes, time(|| Ui::new(SURFACE, table(rows)), |ui| ui.layout().nodes.len()));
        }
        if wanted("rebuild") {
            let work = |ui: &mut Ui<Msg>| {
                ui.set_root(table(rows));
                ui.layout().nodes.len()
            };
            report("new tree, nothing changed", nodes, time(|| laid_out(table(rows)), work));
        }
        if wanted("paint") {
            report("display list", nodes, time(|| laid_out(table(rows)), |ui| ui.display_list().len()));
        }
        if wanted("access") {
            announced(rows);
        }
        if wanted("hover") {
            let work = |ui: &mut Ui<Msg>| {
                let position = Point::new(middle.x, middle.y + 10.0);
                ui.handle(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
                ui.display_list().len()
            };
            report("hover moves a row, then display list", nodes, time(|| laid_out(table(rows)), work));
        }
        if wanted("scroll") {
            let work = |ui: &mut Ui<Msg>| {
                ui.handle(Event::Scroll { position: middle, delta: Point::new(0.0, 30.0) });
                ui.display_list().len()
            };
            report("scroll one row, then display list", nodes, time(|| laid_out(table(rows)), work));
        }
        if wanted("culled") {
            let culled = || {
                column()
                    .size(SURFACE.width, SURFACE.height)
                    .pad(16)
                    .child(scroll().key("table").cull().expand(1).gap(2).children((0..rows).map(table_row)))
            };
            let work = |ui: &mut Ui<Msg>| {
                ui.handle(Event::Scroll { position: middle, delta: Point::new(0.0, 30.0) });
                ui.display_list().len()
            };
            report("scroll one row in a region that culls", nodes, time(|| laid_out(culled()), work));
        }
        if wanted("state") {
            let work = |ui: &mut Ui<Msg>| {
                ui.activate_key("counter-3");
                ui.layout().nodes.len()
            };
            report("one component's state changes", rows * 3, time(|| laid_out(counters(rows)), work));
        }
    }
    if wanted("grid") {
        let (rows, columns) = (5_000, 5_000);
        let cell = move |row: usize, across: usize| {
            column()
                .pad(6)
                .background(Color::hex(0x20_2030))
                .on_press(Msg::Pick(row * columns + across))
                .child(text(format!("{row}x{across}")))
        };
        let table = move || {
            let cells = grid(Tracks::uniform(rows, 64.0), Tracks::uniform(columns, 64.0), cell).pin(1, 1).expand(1);
            column().size(SURFACE.width, SURFACE.height).child(cells)
        };
        let work = |ui: &mut Ui<Msg>| {
            ui.handle(Event::Scroll { position: middle, delta: Point::new(23.0, 37.0) });
            ui.display_list().len()
        };
        report("scroll a grid of 25 million cells diagonally", rows * columns, time(|| laid_out(table()), work));
    }
    if wanted("virtual") {
        let rows = 1_000_000;
        let work = |ui: &mut Ui<Msg>| {
            ui.handle(Event::Scroll { position: middle, delta: Point::new(0.0, 30.0) });
            ui.display_list().len()
        };
        report("scroll a virtual list of a million rows", rows, time(|| laid_out(virtual_table(rows)), work));
    }
}
