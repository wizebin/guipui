use crate::element::{Element, Kind};
use crate::ui::layout::{Content, Props};
use crate::ui::tree::sizing::content_inset;

pub(super) fn border_of<M>(element: &Element<M>) -> f32 {
    element.paint.border.map_or(0.0, |border| border.width)
}

fn content_of<M>(element: &Element<M>) -> Content {
    match &element.kind {
        Kind::Text(content) => Content::Text(content.clone()),
        Kind::Input(content) => Content::Input(content.clone()),
        Kind::Image(source) => Content::Image(source.clone()),
        Kind::Strokes(strokes) => Content::Strokes(strokes.clone()),
        _ => Content::None,
    }
}

pub(super) fn props_of<M>(element: &Element<M>) -> Props {
    if element.part_motion.is_some() && !matches!(element.kind, Kind::Text(_)) {
        log::warn!("`motion_each` moves the parts of a text, and does nothing for {:?}", element.key);
    }
    Props {
        key: element.key.clone(),
        content: content_of(element),
        paint: element.paint,
        states: element.states.clone(),
        focusable: element.focusable,
        blocks_pointer: element.blocks_pointer,
        keeps_drags: element.keeps_drags,
        motion: element.motion.clone(),
        part_motion: element.part_motion.clone(),
        transform: element.transform,
        group: element.group.clone(),
        clips: element.clips,
        cursor: element.cursor,
        semantics: element.semantics.clone(),
        hint: element.hint.clone(),
        selectable: element.selectable,
        bare: element.bare,
        sticks: element.sticks,
        culls: element.culls,
        selection_group: element.selection_group,
        selection_column: element.selection_column,
        transition: element.transition,
        focus_scope: element.focus_scope,
        autofocus: element.autofocus,
        place: element.place.clone(),
        effect: element.effect.clone(),
        entry: element.entry.clone(),
        native: element.native.clone(),
        panel: element.panel.clone(),
        inset: content_inset(&element.style, border_of(element)),
    }
}

/// A motion is a closure, which can't be compared, so an element with one counts as changed.
pub(super) fn same_props<M>(props: &Props, element: &Element<M>) -> bool {
    let same_content = match (&props.content, &element.kind) {
        (Content::Text(shown), Kind::Text(content)) => shown == content,
        (Content::Input(shown), Kind::Input(content)) => shown == content,
        (Content::Image(shown), Kind::Image(source)) => shown == source,
        (Content::Strokes(shown), Kind::Strokes(strokes)) => shown == strokes,
        (Content::None, kind) => !matches!(kind, Kind::Text(_) | Kind::Input(_) | Kind::Image(_) | Kind::Strokes(_)),
        _ => false,
    };
    props.motion.is_none()
        && element.motion.is_none()
        && props.part_motion.is_none()
        && element.part_motion.is_none()
        && same_content
        && props.key == element.key
        && props.paint == element.paint
        && props.states == element.states
        && props.focusable == element.focusable
        && props.blocks_pointer == element.blocks_pointer
        && props.keeps_drags == element.keeps_drags
        && props.transform == element.transform
        && props.group == element.group
        && props.clips == element.clips
        && props.cursor == element.cursor
        && props.semantics == element.semantics
        && props.hint == element.hint
        && props.selectable == element.selectable
        && props.bare == element.bare
        && props.sticks == element.sticks
        && props.culls == element.culls
        && props.selection_group == element.selection_group
        && props.selection_column == element.selection_column
        && props.transition == element.transition
        && props.focus_scope == element.focus_scope
        && props.autofocus == element.autofocus
        && props.place == element.place
        && props.effect == element.effect
        && props.entry == element.entry
        && props.native == element.native
        && props.panel == element.panel
        && props.inset == content_inset(&element.style, border_of(element))
}

pub(super) fn same_shape<M>(old: &Kind<M>, new: &Kind<M>) -> bool {
    match (old, new) {
        (Kind::Line { axis }, Kind::Line { axis: other })
        | (Kind::Wrap { axis }, Kind::Wrap { axis: other })
        | (Kind::Scroll { axis }, Kind::Scroll { axis: other }) => axis == other,
        (Kind::Stack, Kind::Stack) | (Kind::Hole, Kind::Hole) => true,
        (Kind::Tiles { min }, Kind::Tiles { min: other }) => min == other,
        (
            Kind::List { axis, count, extent, rows, .. },
            Kind::List { axis: other_axis, count: other_count, extent: other_extent, rows: other_rows, .. },
        ) => axis == other_axis && count == other_count && extent == other_extent && rows == other_rows,
        (
            Kind::Grid { rows, columns, pinned_rows, pinned_columns, .. },
            Kind::Grid {
                rows: other_rows,
                columns: other_columns,
                pinned_rows: other_pinned_rows,
                pinned_columns: other_pinned_columns,
                ..
            },
        ) => {
            rows == other_rows
                && columns == other_columns
                && pinned_rows == other_pinned_rows
                && pinned_columns == other_pinned_columns
        }
        (Kind::Text(content), Kind::Text(other)) => content == other,
        (Kind::Part(part), Kind::Part(other)) => part == other,
        (Kind::Input(content), Kind::Input(other)) => {
            content.shown() == other.shown()
                && content.masked == other.masked
                && content.multiline == other.multiline
                && content.code.is_some() == other.code.is_some()
        }
        (Kind::Image(source), Kind::Image(other)) => source == other,
        (Kind::Strokes(strokes), Kind::Strokes(other)) => strokes.size() == other.size(),
        _ => false,
    }
}

/// Whether what one made is still of use to the other, as when there's only another row.
pub(super) fn same_rows<M>(old: &Kind<M>, new: &Kind<M>) -> bool {
    match (old, new) {
        (Kind::List { axis, rows, .. }, Kind::List { axis: other_axis, rows: other_rows, .. }) => {
            axis == other_axis && rows == other_rows
        }
        (Kind::Grid { .. }, Kind::Grid { .. }) => true,
        _ => false,
    }
}

pub(super) fn builds_children<M>(kind: &Kind<M>) -> bool {
    matches!(kind, Kind::List { .. } | Kind::Grid { .. })
}

pub(super) fn holds_children<M>(kind: &Kind<M>) -> bool {
    matches!(
        kind,
        Kind::Line { .. } | Kind::Wrap { .. } | Kind::Stack | Kind::Tiles { .. } | Kind::Scroll { .. } | Kind::Text(_)
    )
}
