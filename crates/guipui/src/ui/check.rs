//! Whether what's kept from before is what would be made from nothing.

use std::fmt::Debug;

use crate::geometry::{Point, Rect};
use crate::paint::display::{display_list, pose_of, transforms, whole_list};
use crate::paint::image::Textures;
use crate::paint::projection::Projection;
use crate::paint::raster::rasterize;
use crate::ui::layout::{Layout, Node, Place, Props};
use crate::ui::tree::Pass;
use crate::ui::{ScrollState, Ui};

/// What's in lists in lists may take a few to be as long as it is.
#[cfg(feature = "testing")]
const FRAMES: usize = 16;
const POINTS: usize = 8;
/// Things drawn apart and put down as one are rounded once more, for each layer they're in.
const ROUNDED: u8 = 3;

type Difference = Option<(&'static str, String, String)>;

fn differ<Field: PartialEq + Debug>(name: &'static str, kept: &Field, fresh: &Field) -> Difference {
    if kept == fresh {
        return None;
    }
    // What isn't a number is never equal to itself.
    let (kept, fresh) = (format!("{kept:?}"), format!("{fresh:?}"));
    (kept != fresh || !kept.contains("NaN")).then_some((name, kept, fresh))
}

/// Names each field, so that a new one has to be added here to compile. Of closures, only whether there is one can be told.
macro_rules! first_difference {
    ($type:ident, $kept:expr, $fresh:expr, all { $($field:ident),+ $(,)? }, there { $($there:ident),+ }, left { $($left:ident),* }) => {{
        let $type { $($field,)+ $($there,)+ $($left: _,)* } = $kept;
        None$(.or_else(|| differ(stringify!($field), $field, &$fresh.$field)))+
            $(.or_else(|| differ(stringify!($there), &$there.is_some(), &$fresh.$there.is_some())))+
    }};
}

fn props_differ(kept: &Props, fresh: &Props) -> Difference {
    first_difference!(
        Props,
        kept,
        fresh,
        all {
            key,
            content,
            paint,
            states,
            focusable,
            blocks_pointer,
            keeps_drags,
            transform,
            group,
            clips,
            cursor,
            semantics,
            hint,
            selectable,
            bare,
            sticks,
            culls,
            selection_group,
            selection_column,
            transition,
            focus_scope,
            autofocus,
            place,
            entry,
            native,
            panel,
            inset
        },
        there { motion, part_motion, effect },
        left {}
    )
}

fn nodes_differ<M>(kept: &Node<M>, fresh: &Node<M>) -> Difference {
    let difference = first_difference!(
        Node,
        kept,
        fresh,
        all {
            id,
            parent,
            rect,
            clip,
            within,
            scroll,
            across,
            pinned_x,
            pinned_y,
            floating,
            afloat_on,
            disabled,
            dims,
            extent,
            cell,
            place_among,
            pieces,
            gist,
            ink,
            called
        },
        there { handlers },
        left { props }
    );
    difference.or_else(|| props_differ(&kept.props, &fresh.props))
}

fn layouts_differ<M>(kept: &Layout<M>, fresh: &Layout<M>) -> Option<String> {
    let name = |node: &Node<M>| format!("{:?} {:?} {:?}", node.id, node.key, node.text());
    for (place, (one, other)) in kept.nodes.iter().zip(&fresh.nodes).enumerate() {
        if let Some((field, was, is)) = nodes_differ(one, other) {
            let (one, other) = (name(one), name(other));
            return Some(format!("node {place}, {one}: {field} is kept as {was}, and new it's {is}, for {other}"));
        }
    }
    let longer = if kept.nodes.len() > fresh.nodes.len() { kept } else { fresh };
    if let Some(node) = longer.nodes.get(kept.nodes.len().min(fresh.nodes.len())) {
        return Some(format!(
            "{} nodes are kept, and new there are {}: {}",
            kept.nodes.len(),
            fresh.nodes.len(),
            name(node)
        ));
    }
    (kept.index != fresh.index || kept.found != fresh.found).then(|| "what's found in it differs".to_owned())
}

impl<M: Clone + 'static> Ui<M> {
    /// Lays everything out from nothing and says how what's kept differs from that, if it does. It has to run every
    /// component again, so what they render may depend on nothing but their props, state and context.
    ///
    /// Needs the `testing` feature.
    #[cfg(feature = "testing")]
    pub fn check(&mut self) -> Result<(), String> {
        for _ in 0..FRAMES {
            self.refresh();
            if self.is_at_rest() {
                break;
            }
        }
        self.check_layout()
    }

    pub(super) fn check_layout(&mut self) -> Result<(), String> {
        if !self.is_at_rest() {
            return Err("it never comes to rest".to_owned());
        }
        let over = self.drawn_text_menu();
        let stuck = self.stuck_to_end();
        let scrolls = &self.scrolls;
        let offsets = |id, axis| {
            let state: Option<&ScrollState> = scrolls.get(&(id, axis));
            state.filter(|_| !stuck.contains(&(id, axis))).map(|state| state.offset)
        };
        let rooms = [self.room(), self.clear_room()];
        let pass = Pass {
            screen: rooms[0].size(),
            measure: &*self.measure,
            offsets: &offsets,
            keep: self.focus,
            snap: self.pixel_snap,
        };
        let told = |layout: &Layout<M>| -> Vec<Option<Rect>> {
            layout.nodes.iter().map(|node| node.place.as_ref().map(Place::get)).collect()
        };
        let before = told(&self.layout);
        let fresh = self.tree.anew(&self.root, over.as_ref(), pass);
        let mut layout = Layout::default();
        fresh.snapshot(self.size, rooms, &offsets, self.pixel_snap, &mut layout, self.menu_target());
        let fresh = layout;
        match layouts_differ(&self.layout, &fresh) {
            Some(why) => Err(why),
            None if told(&fresh) != before => Err("a `Place` was told of somewhere else".to_owned()),
            None => self.check_seen(),
        }
    }

    /// Whether what's passed over, as it can't be seen, really can't.
    fn check_seen(&self) -> Result<(), String> {
        let lists = [display_list, whole_list].map(|list| self.with_interaction(|given| list(&self.layout, given)));
        // Between pixels, a layer cuts an edge softly where a clip doesn't.
        if lists[0] != lists[1] && self.pixel_snap.is_some() {
            let fonts = self.measure.fonts().cloned().unwrap_or_default();
            let [some, all] = lists.map(|list| rasterize(&list, self.size, self.scale(), &fonts, &Textures::new()));
            let apart = some.data.iter().zip(&all.data).map(|(one, other)| one.abs_diff(*other)).max();
            if apart.is_some_and(|apart| apart > ROUNDED) {
                return Err(format!("what's drawn is {apart:?} out where something isn't seen to be in sight"));
            }
        }
        let moved = self.with_interaction(|interaction| transforms(&self.layout, interaction));
        let mut whole: Vec<Projection> = Vec::new();
        for (index, node) in self.layout.nodes.iter().enumerate() {
            let outer = node.drawn_in().map_or(Projection::IDENTITY, |parent| whole[parent]);
            let own = self.with_interaction(|interaction| pose_of(node, interaction));
            whole.push(own.map_or(outer, |own| own.transform.projection(&node.rect).then(outer)));
            let found = moved.as_ref().map_or(Projection::IDENTITY, |moved| *moved.inside(index));
            if found != whole[index] && !format!("{found:?}").contains("NaN") {
                return Err(format!("node {index} is moved by {:?}, and is taken to be by {found:?}", whole[index]));
            }
        }
        for place in 0..POINTS * POINTS {
            let along = |place: usize, size: f32| size * (place as f32 + 0.5) / POINTS as f32;
            let point = Point::new(along(place % POINTS, self.size.width), along(place / POINTS, self.size.height));
            let under = |(index, node): &(usize, &Node<M>)| match &moved {
                None => node.contains(point),
                Some(moved) => self.shows_at(moved, *index, point),
            };
            let nodes = self.layout.nodes[self.layout.all_on(None)].iter().enumerate();
            let whole = nodes.rev().find(under).map(|(index, _)| index);
            let found = self.hit(point, |_| true);
            if found != whole && found.is_none_or(|found| self.layout.panel_of(found).is_none()) {
                return Err(format!("{whole:?} is at {point:?}, and isn't found there"));
            }
        }
        Ok(())
    }
}
