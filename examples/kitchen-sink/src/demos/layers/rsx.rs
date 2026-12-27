use guipui::component::{Callback, Cx};
use guipui::element::{Element, canvas};
use guipui::geometry::Point;
use guipui::paint::canvas::Canvas;
use guipui::paint::image::Pixmap;
use guipui::paint::{Blend, Color};
use guipui::style::{Align, Justify, Length};
use guipui_macros::{component, rsx};
use guipui_widgets::controls::slider;
use guipui_widgets::theme::theme;

use crate::app::Msg;

const HILLS: &[u8] = include_bytes!("../../../assets/hills.png");
const BLENDS: [(&str, Blend); 4] =
    [("Normal", Blend::Normal), ("Multiply", Blend::Multiply), ("Screen", Blend::Screen), ("Add", Blend::Add)];
const PINK: Color = Color::srgb(0.95, 0.35, 0.6);
const BLUE: Color = Color::srgb(0.2, 0.5, 0.95);
const MOST_BLUR: f32 = 24.0;

fn hills() -> Canvas {
    let Ok(picture) = Pixmap::decode_png(HILLS) else { return Canvas::new(1, 1) };
    let shown = Canvas::new(picture.width, picture.height);
    shown.draw(|painter| painter.picture(&picture, Point::ZERO));
    shown
}

fn pair(solid: f32) -> Element<Msg> {
    rsx! {
        <row gap=-24>
            <column size=(64, 64) radius=32 background={PINK} opacity={solid} />
            <column size=(64, 64) radius=32 background={BLUE} opacity={solid} />
        </row>
    }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let hills = cx.state("hills", hills).get().clone();
    let blur = cx.state("blur", || 8.0f32);
    let solid = cx.state("solid", || 0.5f32);
    let blurred = blur.setter();
    let blurred = Callback::new(move |along: f32| blurred.set(along * MOST_BLUR));
    let picture = || canvas(&hills).size(Length::Fill(1.0), Length::Fill(1.0));
    let blends = BLENDS.map(|(name, blend)| {
        rsx! {
            <column gap=6 align={Align::Center}>
                <stack size=(96, 72) radius=14 clip>
                    {picture()}
                    <column size=(Length::Fill(1.0), Length::Fill(1.0)) align={Align::Center}
                        justify={Justify::Center}>
                        <column size=(48, 48) radius=24 background={PINK} blend={blend} />
                    </column>
                </stack>
                <text font_size=13 color={theme.muted}>{name}</text>
            </column>
        }
    });
    rsx! {
        <column gap=16>
            <stack height=220 max_width=440 radius=20 clip>
                {picture()}
                <column size=(Length::Fill(1.0), Length::Fill(1.0)) align={Align::Center} justify={Justify::Center}>
                    <column pad=20 radius=18 background={Color::WHITE.with_alpha(0.15)}
                        border=(1, Color::WHITE.with_alpha(0.35)) backdrop_blur={*blur.get()}>
                        <text font_size=20 weight=600 color={Color::WHITE}>"Frosted glass"</text>
                    </column>
                </column>
            </stack>
            {slider(&theme, blur.get() / MOST_BLUR, blurred).key("blur").label("Blur").max_width(320)}
            <wrap gap=16>{blends}</wrap>
            <row gap=32>
                <column gap=6>
                    {pair(*solid.get())}
                    <text font_size=13 color={theme.muted}>"Each by itself"</text>
                </column>
                <column gap=6>
                    {pair(1.0).opacity(*solid.get())}
                    <text font_size=13 color={theme.muted}>"As one"</text>
                </column>
            </row>
            {slider(&theme, *solid.get(), solid.setter()).key("solid").label("Opacity").max_width(320)}
        </column>
    }
}
