use guipui::element::Element;
use guipui_macros::rsx;

fn main() {
    let _: Element<()> = rsx! { <column><row></column> };
}
