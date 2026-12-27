use guipui::element::Element;
use guipui_macros::rsx;

fn main() {
    let _: Element<()> = rsx! { <list count=3 extent=40 /> };
}
