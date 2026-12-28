use guipui::component::{Cx, Function};
use guipui::element::Element;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::switch;
use guipui_widgets::line_chart::{Line, LineChartProps, line_chart};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::contributions::MONTHS;

const WALKED: [f64; 12] = [62.0, 71.0, 88.0, 104.0, 131.0, 142.0, 156.0, 149.0, 128.0, 109.0, 84.0, 73.0];
const CYCLED: [f64; 12] = [18.0, 24.0, 41.0, 63.0, 92.0, 118.0, 121.0, 112.0, 87.0, 58.0, 33.0, 21.0];
/// The pool was closed in the spring.
const SWAM: [f64; 12] = [14.0, 15.0, f64::NAN, f64::NAN, f64::NAN, 26.0, 38.0, 35.0, 19.0, 28.0, 15.0, 14.0];

fn line(name: &str, months: [f64; 12]) -> Line {
    let points: Vec<(f64, f64)> = months.into_iter().enumerate().map(|(month, far)| (month as f64, far)).collect();
    Line::new(name, points)
}

fn month(place: f64) -> String {
    MONTHS[place as usize % 12][..3].to_owned()
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let filled = cx.state("filled", || false);
    let as_table = cx.state("as table", || false);
    let lines = vec![line("Walked", WALKED), line("Cycled", CYCLED), line("Swam", SWAM)];
    let distance = line_chart(LineChartProps {
        up_words: Function::new(|far| format!("{far} km")),
        across_words: Function::new(month),
        across_marks: Some([0.0, 2.0, 4.0, 6.0, 8.0, 10.0].into()),
        filled: *filled.get(),
        as_table: *as_table.get(),
        ..LineChartProps::new("distance", "Kilometres a month", lines)
    });
    let fill = switch(&theme, *filled.get(), "Fill beneath the lines").key("fill").on_press(filled.toggle());
    let numbers = switch(&theme, *as_table.get(), "As a table").key("as-table").on_press(as_table.toggle());
    rsx! {
        <column gap=12>
            <text font_size={theme.text_size + 1.0} weight=600 color={theme.text}>"Kilometres a month"</text>
            {distance}
            <row gap=20>{fill}{numbers}</row>
        </column>
    }
}
