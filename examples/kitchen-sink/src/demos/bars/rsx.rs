use guipui::component::{Cx, Screen};
use guipui::element::Element;
use guipui::geometry::{Insets, Rect, Size};
use guipui::style::{Align, Justify};
use guipui_macros::{component, rsx};
use guipui_widgets::bars::{BarItem, BarsProps, bars};
use guipui_widgets::choice::segmented;
use guipui_widgets::icons::Icon;
use guipui_widgets::theme::theme;

use crate::app::Msg;

const FOLDS: Size = Size { width: 300.0, height: 420.0 };
const CLOCK: Rect = Rect { x: 220.0, y: 0.0, width: 80.0, height: 90.0 };
const PLACES: [(&str, Icon); 3] = [("Home", Icon::Grid), ("People", Icon::Person), ("Saved", Icon::Star)];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let folds = cx.state("folds", || 1usize);
    let place = cx.state("place", || 0usize);
    let (screen, clock) = if *folds.get() == 1 {
        let safe_area = Insets { right: 80.0, ..Insets::ZERO };
        (Screen { size: FOLDS, safe_area, covered: vec![CLOCK], keyboard: 0.0 }, CLOCK)
    } else {
        let safe_area = Insets { top: 36.0, ..Insets::ZERO };
        let size = Size::new(260.0, 420.0);
        (Screen { size, safe_area, ..Screen::default() }, Rect::new(0.0, 0.0, 90.0, 36.0))
    };
    let props = BarsProps {
        leading: vec![BarItem::new("Back", Icon::Left, place.set(0))],
        tabs: PLACES
            .iter()
            .enumerate()
            .map(|(at, (name, icon))| {
                let waiting = (*name == "People").then_some("2 new messages");
                BarItem::new(*name, *icon, place.set(at)).marked(waiting)
            })
            .collect(),
        chosen: Some(*place.get()),
        ..BarsProps::new(PLACES[*place.get()].0)
    };
    let page = rsx! {
        <column fill pad=16>
            <text color={theme.muted}>"The page has what's left."</text>
        </column>
    };
    let size = screen.size;
    let beside = Insets { left: clock.x, ..Insets::ZERO };
    rsx! {
        <column gap=14 align={Align::Start}>
            {segmented(&theme, "phone", &["Phone", "Folding phone"], *folds.get(), folds.setter())}
            <stack size={(size.width, size.height)} radius=28 clip border=(1, theme.line) provide={screen}>
                {bars(props, page)}
                <row margin={beside} size={(clock.width, clock.height)} align={Align::Center} justify={Justify::Center}>
                    <text weight=600 color={theme.muted}>"9:41"</text>
                </row>
            </stack>
        </column>
    }
}
