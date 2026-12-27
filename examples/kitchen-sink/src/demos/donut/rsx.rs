use guipui::element::Element;
use guipui_macros::{component, rsx};

use crate::app::Msg;
use crate::kit::donut::{DonutProps, Slice, donut};

#[component]
pub fn demo() -> Element<Msg> {
    let slices = vec![
        Slice::new("Photos", 212.0),
        Slice::new("Music", 96.0),
        Slice::new("Projects", 71.0),
        Slice::new("Mail", 18.0),
        Slice::new("Other", 34.0),
    ];
    rsx! { <donut name="storage" title="Storage used" slices={slices} unit=" GB" /> }
}
