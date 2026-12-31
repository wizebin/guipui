use guipui::element::Element;
use guipui::geometry::Size;
use guipui::ui::Ui;

pub fn ui<M: Clone + 'static>(root: Element<M>) -> Ui<M> {
    Ui::new(Size::new(400.0, 300.0), root)
}

pub fn laid_out<M: Clone + 'static>(root: Element<M>) -> Vec<String> {
    let mut ui = ui(root);
    let nodes = &ui.layout().nodes;
    let lines = nodes
        .iter()
        .map(|node| format!("{:?} {:?} {:?} {:?} {}", node.rect, node.key, node.content, node.paint, node.focusable));
    lines.collect()
}

#[track_caller]
pub fn assert_same<M: Clone + 'static>(from_macro: Element<M>, from_builders: Element<M>) {
    assert_eq!(laid_out(from_macro), laid_out(from_builders));
}
