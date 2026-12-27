use std::time::{Duration, Instant};

use super::support::Bench;
use crate::app::pointer::Gesture;

pub fn crowd(count: usize) -> String {
    let mut text = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1000 800"><defs><linearGradient id="fade"><stop stop-color="#5b8def"/><stop offset="1" stop-color="#ec4899"/></linearGradient></defs>"##,
    );
    for index in 0..count {
        let (x, y) = ((index % 25) * 40, (index / 25) * 40);
        text += &match index % 4 {
            0 => format!(r##"<rect x="{x}" y="{y}" width="30" height="30" rx="4" fill="url(#fade)"/>"##),
            1 => format!(
                r##"<circle cx="{}" cy="{}" r="16" fill="#22c55e" stroke="#14532d" stroke-width="2"/>"##,
                x + 16,
                y + 16
            ),
            2 => format!(r##"<path d="M{x} {y}c10 30 20 -10 30 20s-20 10 -30 0z" fill="#f97316"/>"##),
            _ => {
                format!(r##"<g transform="translate({x} {y})"><polygon points="15,0 30,30 0,30" fill="#a855f7"/></g>"##)
            }
        };
    }
    text + "</svg>"
}

fn report(name: &str, mut times: Vec<Duration>) -> Duration {
    times.sort();
    let at = |part: usize| times[(times.len() * part / 100).min(times.len() - 1)];
    println!("{name}: median {:.2?}, 95th {:.2?}, worst {:.2?}", at(50), at(95), at(100));
    at(50)
}

#[test]
#[ignore = "a measurement"]
fn dragging_among_five_hundred_shapes() {
    for (name, start, to) in [
        ("move one", (15.0, 15.0), (400.0, 300.0)),
        ("resize one", (30.0, 30.0), (300.0, 300.0)),
        ("move all", (415.0, 415.0), (500.0, 450.0)),
    ] {
        let mut bench = Bench::with(&crowd(500));
        if name == "move all" {
            bench.tell(crate::app::Msg::Do(crate::app::commands::Command::SelectAll));
        } else {
            bench.click(15.0, 15.0);
        }
        bench.app.collect();
        bench.down(start.0, start.1);
        let mut handled = Vec::new();
        for step in 1..=120 {
            let along = f64::from(step) / 120.0;
            let (x, y) = (start.0 + (to.0 - start.0) * along, start.1 + (to.1 - start.1) * along);
            let position = bench.screen(x, y);
            let begun = Instant::now();
            let response = bench.ui.handle(guipui::event::Event::PointerMove {
                pointer: guipui::event::PointerId::MOUSE,
                position,
                kind: guipui::event::PointerKind::Mouse,
            });
            response.messages.into_iter().for_each(|message| {
                bench.app.update(message);
            });
            bench.ui.set_root(crate::view::view(&bench.app));
            bench.ui.layout();
            handled.push(begun.elapsed());
        }
        assert!(matches!(bench.app.gesture, Some(Gesture::Move(_) | Gesture::Resize(_))), "{name}");
        let typical = report(&format!("{name}, each move"), handled);
        let begun = Instant::now();
        bench.up(to.0, to.1);
        println!("{name}, letting go {:.2?}", begun.elapsed());
        assert!(cfg!(debug_assertions) || typical < Duration::from_millis(8), "{typical:?}");
    }
}
