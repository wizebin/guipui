use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::Element;
use guipui::geometry::{Insets, Point};
use guipui::paint::Transform;
use guipui::platform::Cursor;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::fade::fade_edges;
use guipui_widgets::pages::{PagesProps, pages};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const PLACES: [&str; 3] = ["Morning", "Noon", "Evening"];
const TODO: [&str; 8] = ["Stretch", "Water", "A walk", "Read", "Write", "Call home", "Cook", "Rest"];
const WIDTH: f32 = 300.0;
const HEIGHT: f32 = 320.0;
const TAB: f32 = 88.0;
const BAR: f32 = 44.0;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let open = cx.state("open", || 0usize);
    let pages = pages(cx, PagesProps::new(*open.get(), PLACES.len(), open.setter().into()));
    let marker = pages.along().motion(|along| Transform {
        translate: Point::new(along * TAB, 0.0),
        scale: Point::new(1.0 + (along - along.round()).abs(), 1.0),
        ..Transform::default()
    });
    let under = Insets { left: TAB * 0.25, bottom: 4.0, ..Insets::ZERO };
    let line = |words: &str| {
        rsx! { <row pad=12 paint={theme.boxed(theme.raised, theme.line)}><text color={theme.text}>{words}</text></row> }
    };
    let near = PLACES.iter().enumerate().filter(|(place, _)| pages.is_near(*place)).map(|(place, name)| {
        let lines: Vec<_> = TODO.iter().map(|what| line(&format!("{what} in the {}", name.to_lowercase()))).collect();
        let around = Insets { top: 16.0, right: 16.0, bottom: BAR + 28.0, left: 16.0 };
        let page = rsx! { <scroll key={*name} fill gap=8 padding={around}>{lines}</scroll> };
        pages.page(place, fade_edges(Insets { top: 16.0, ..Insets::ZERO }, page))
    });
    let near: Vec<_> = near.collect();
    let tab = |(place, name): (usize, &&'static str)| {
        let chosen = place == *open.get();
        rsx! {
            <row
                key={format!("tab-{name}")}
                size={(TAB, BAR)}
                center_content
                role={Role::Tab}
                selected={chosen}
                cursor={Cursor::Pointer}
                on_press={open.set(place)}
            >
                <text color={if chosen { theme.accent } else { theme.muted }}>{*name}</text>
            </row>
        }
    };
    let tabs: Vec<_> = PLACES.iter().enumerate().map(tab).collect();
    rsx! {
        <stack size={(WIDTH, HEIGHT)} radius={theme.radius} border=(1, theme.line) clip>
            {pages.swiped(rsx! { <stack fill>{near}</stack> })}
            <stack
                absolute
                align_x={Align::Center}
                align_y={Align::End}
                margin=12
                radius={BAR * 0.5}
                background={theme.surface}
                border=(1, theme.line)
                blocks_pointer=true
                role={Role::TabList}
            >
                <row>{tabs}</row>
                <row
                    absolute
                    align_y={Align::End}
                    margin={under}
                    size={(TAB * 0.5, 3)}
                    radius=1.5
                    background={theme.accent}
                    motion={marker}
                />
            </stack>
        </stack>
    }
}
