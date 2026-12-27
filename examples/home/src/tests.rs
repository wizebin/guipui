use guipui::access::Role;
use guipui::geometry::Size;
use guipui::ui::Ui;
use guipui_widgets::theme::Theme;

use crate::Msg;
use crate::kit::backdrop::Flow;
use crate::page::{PageProps, page};

fn at(width: f32) -> Ui<Msg> {
    Ui::new(Size::new(width, 900.0), page(PageProps { flow: Flow::default() }).provide(Theme::DARK))
}

#[test]
fn every_link_goes_somewhere_of_ours() {
    let mut ui = at(1200.0);
    let links = [
        ("See everything it does", "https://kitchensink.guipui.com"),
        ("Rust docs", "https://guipui.com/docs/"),
        ("Docs for LLMs", "https://guipui.com/llms/"),
        ("GitHub", "https://github.com/wizebin/guipui"),
    ];
    for (name, address) in links {
        assert_eq!(ui.activate_role(Role::Link, name).messages, [Msg::Visit(address.to_owned())]);
    }
    for host in ["kitchensink", "svgeditor", "animator", "byteexplorer", "diskspace", "screenshot"] {
        assert_eq!(ui.click_key(host).messages, [Msg::Visit(format!("https://{host}.guipui.com"))]);
    }
}

#[test]
fn nothing_is_wider_than_a_phone() {
    let mut ui = at(360.0);
    let page = ui.rect("page");
    assert_eq!(page.width, 360.0);
    for key in ["cube", "kitchen", "screenshot", "install", "counter"] {
        let rect = ui.rect(key);
        assert!(rect.x >= 0.0 && rect.x + rect.width <= 360.0, "{key}: {rect:?}");
    }
}
