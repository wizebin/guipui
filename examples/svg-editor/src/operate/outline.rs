use kurbo::Rect;

use super::details::note;
use super::painting::{Channel, Coat, coat_of};
use crate::drawing::Drawing;
use crate::shape::Kind;
use crate::xml::Key;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: Key,
    pub kind: Kind,
    pub name: Option<String>,
    pub description: Option<String>,
    pub parent: Option<Key>,
    pub bounds: Option<Rect>,
    pub fill: Option<Coat>,
    pub stroke: Option<Coat>,
    pub hidden: bool,
}

pub fn outline(drawing: &mut Drawing) -> Vec<Entry> {
    let scene = drawing.scene();
    let entries = scene.items.iter().map(|item| {
        let element = drawing.document().find(item.key);
        let note = |tag: &str| element.as_ref().and_then(|element| note(element, tag));
        let coat = |channel: Channel| coat_of(drawing, item.key, channel).ok().filter(|_| item.kind != Kind::Group);
        Entry {
            key: item.key,
            kind: item.kind,
            name: note("title"),
            description: note("desc"),
            parent: item.parent.map(|parent| scene.items[parent].key),
            bounds: item.bounds,
            fill: coat(Channel::Fill),
            stroke: coat(Channel::Stroke),
            hidden: item.hidden,
        }
    });
    entries.collect()
}
