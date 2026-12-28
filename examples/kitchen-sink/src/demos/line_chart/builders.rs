use std::sync::Arc;

use guipui::component::Cx;
use guipui::element::{Element, column, row};
use guipui_macros::component;
use guipui_widgets::controls::switch;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::chart::{ChartKind, ChartProps, Series, chart};
use crate::kit::contributions::MONTHS;

const WALKED: [f32; 12] = [62.0, 71.0, 88.0, 104.0, 131.0, 142.0, 156.0, 149.0, 128.0, 109.0, 84.0, 73.0];
const CYCLED: [f32; 12] = [18.0, 24.0, 41.0, 63.0, 92.0, 118.0, 121.0, 112.0, 87.0, 58.0, 33.0, 21.0];
const SWAM: [f32; 12] = [4.0, 5.0, 6.0, 9.0, 14.0, 26.0, 38.0, 35.0, 19.0, 8.0, 5.0, 4.0];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let washed = cx.state("washed", || false);
    let months: Vec<Arc<str>> = MONTHS.map(|month| month[..3].into()).to_vec();
    let fill = switch(&theme, *washed.get(), "Fill beneath the lines").key("wash").on_press(washed.toggle());
    let distance = chart(ChartProps {
        name: "distance",
        title: "Kilometres a month".into(),
        kind: if *washed.get() { ChartKind::Areas } else { ChartKind::Lines },
        labels: months,
        series: vec![Series::new("Walked", &WALKED), Series::new("Cycled", &CYCLED), Series::new("Swam", &SWAM)],
        label_every: 2,
        ..ChartProps::default()
    });
    column().gap(12).child(distance).child(row().child(fill))
}
