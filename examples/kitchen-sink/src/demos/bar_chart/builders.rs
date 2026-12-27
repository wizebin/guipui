use std::sync::Arc;

use guipui::component::Cx;
use guipui::element::{Element, column, row};
use guipui_macros::component;
use guipui_widgets::controls::switch;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::chart::{ChartKind, ChartProps, Series, chart};

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let stacked = cx.state("stacked", || false);
    let days: Vec<Arc<str>> = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].map(Arc::from).to_vec();
    let bakery = chart(ChartProps {
        name: "bakery",
        title: "Loaves sold".into(),
        kind: if *stacked.get() { ChartKind::Stacked } else { ChartKind::Bars },
        labels: days,
        series: vec![
            Series::new("Rye", &[34.0, 41.0, 38.0, 52.0, 74.0, 91.0]),
            Series::new("Sourdough", &[52.0, 48.0, 61.0, 66.0, 95.0, 118.0]),
        ],
        ..ChartProps::default()
    });
    let stack = switch(&theme, *stacked.get(), "Stack them").key("stack").on_press(stacked.toggle());
    column().gap(12).child(bakery).child(row().child(stack))
}
