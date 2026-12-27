use guipui::element::Element;
use guipui_macros::component;

use crate::app::Msg;
use crate::kit::donut::{DonutProps, Slice, donut};

#[component]
pub fn demo() -> Element<Msg> {
    donut(DonutProps {
        name: "storage",
        title: "Storage used".into(),
        slices: vec![
            Slice::new("Photos", 212.0),
            Slice::new("Music", 96.0),
            Slice::new("Projects", 71.0),
            Slice::new("Mail", 18.0),
            Slice::new("Other", 34.0),
        ],
        unit: " GB".into(),
        ..DonutProps::default()
    })
}
