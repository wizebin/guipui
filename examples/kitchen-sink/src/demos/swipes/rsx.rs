use guipui::animation::{Curve, Feel, Steps};
use guipui::component::{Cx, Update};
use guipui::element::{Element, spacer};
use guipui::event::{Swipe, SwipePhase, SwipeWay};
use guipui::geometry::Point;
use guipui::paint::Transform;
use guipui::platform::Cursor;
use guipui::style::{Align, Length};
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const LETTERS: [&str; 4] = ["Your parcel is here", "Lunch on Friday?", "The bill for March", "Photos from the lake"];
const WIDTH: f32 = 360.0;

fn slid(along: f32) -> Transform {
    let opacity = 1.0 - (along.abs() / WIDTH).min(1.0);
    Transform { translate: Point::new(along, 0.0), opacity, ..Transform::default() }
}

#[component]
fn letter(cx: &mut Cx, title: &'static str, gone: Update) -> Element<Msg> {
    let theme = theme(cx);
    let along = cx.animated("along", 0.0);
    let leave = move |to: f32| Steps::new().ease_to(to, 0.2, Curve::Out).then(gone.clone());
    let (slide, archive) = (along.clone(), along.play(leave(WIDTH)));
    let follow = move |swipe: &Swipe| match swipe.phase {
        SwipePhase::Began | SwipePhase::Moved => slide.set(swipe.moved),
        SwipePhase::Ended if swipe.heading().abs() > WIDTH / 2.0 => slide.play(leave(WIDTH.copysign(swipe.heading()))),
        SwipePhase::Ended | SwipePhase::Cancelled => {
            slide.play(Steps::new().spring_to(0.0, Feel::BOUNCY).from_speed(swipe.speed))
        }
    };
    rsx! {
        <row
            pad_xy={(16, 8)}
            align={Align::Center}
            paint={theme.boxed(theme.raised, theme.line)}
            cursor={Cursor::Grab}
            motion={along.motion(slid)}
            on_swipe={(SwipeWay::Sideways, follow)}
        >
            <text color={theme.text}>{title}</text>
            {spacer()}
            {button(&theme, "Archive", Tone::Plain).key(format!("archive-{title}")).on_press(archive)}
        </row>
    }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let letters = cx.state("letters", || LETTERS.to_vec());
    let gone = |title: &'static str| letters.update(move |letters| letters.retain(|other| *other != title));
    rsx! {
        <column width={Length::Fill(1.0)} max_width={WIDTH} gap=8>
            {letters.get().iter().copied().map(|title| rsx! {
                <Letter key={title} title={title} gone={gone(title)} />
            }).collect::<Vec<_>>()}
            {button(&theme, "Bring them back", Tone::Plain).key("back").on_press(letters.set(LETTERS.to_vec()))}
        </column>
    }
}
