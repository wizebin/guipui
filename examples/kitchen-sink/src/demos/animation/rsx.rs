use guipui::animation::{Curve, Feel, Steps};
use guipui::component::Cx;
use guipui::element::{Element, MotionInput};
use guipui::geometry::Point;
use guipui::paint::{Paint, Pose, Transform};
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;

fn beat(input: &MotionInput) -> Transform {
    let size = if input.less_motion { 1.0 } else { 1.0 + (input.time * 4.0).sin() * 0.12 };
    Transform { scale: Point::new(size, size), ..Transform::default() }
}

fn lifted(input: &MotionInput) -> Pose {
    let size = if input.hovered { 1.15 } else { 1.0 };
    Transform { scale: Point::new(size, size), ..Transform::default() }.settled()
}

fn across(along: f32) -> Transform {
    Transform { translate: Point::new(along, 0.0), ..Transform::default() }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let away = cx.state("away", || false);
    let spring = cx.animated("spring", 0.0);
    spring.aim(if *away.get() { 200.0 } else { 0.0 }, Feel::BOUNCY);

    let trips = cx.state("trips", || 0);
    let lap = cx.animated("lap", 0.0);
    let there_and_back = Steps::new()
        .ease_to(200.0, 0.6, Curve::InOut)
        .wait(0.2)
        .spring_to(0.0, Feel::BOUNCY)
        .then(trips.update(|trips| *trips += 1));
    let made = format!("Trips made: {}", trips.get());
    let lit = theme.danger;
    rsx! {
        <column gap=18>
            <row gap=24 align={Align::Center}>
                <column size={(40, 40)} radius=20 background={theme.accent} motion={beat} />
                <text color={theme.muted} font_size=14>"Always moving, from the time"</text>
            </row>
            <row gap=24 align={Align::Center}>
                <column
                    key="easing"
                    size={(40, 40)}
                    radius=8
                    background={theme.accent}
                    hovered={|paint| Paint { background: Some(lit), radius: 20.0, ..paint }}
                    transition=0.4
                    motion={lifted}
                    blocks_pointer
                />
                <text color={theme.muted} font_size=14>"Point at it: paint eases by itself"</text>
            </row>
            <row width=240>
                <column key="ball" size={(40, 40)} radius=20 background={theme.accent} motion={spring.motion(across)} />
            </row>
            <row>
                {button(&theme, "Spring across", Tone::Primary).key("spring").on_press(away.toggle())}
            </row>
            <row width=240>
                <column key="lap" size={(40, 40)} radius=20 background={theme.accent} motion={lap.motion(across)} />
            </row>
            <row gap=24 align={Align::Center}>
                {button(&theme, "There and back", Tone::Primary).key("trip").on_press(lap.play(there_and_back))}
                <text color={theme.muted} font_size=14>{made}</text>
            </row>
        </column>
    }
}
