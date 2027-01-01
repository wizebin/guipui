use std::collections::{HashMap, HashSet};

use guipui::access::{AccessAction, AccessNode, Live, Named, Role};
use guipui::geometry::{Point, Rect};
use guipui::id::NodeId;
use guipui::text::TextLayout;
use guipui::text::line::Letter;
use guipui::ui::Ui;

use super::kit;
use super::{CELL, custom, set_words, target, update};

/// AccessKit counts the characters of a line in bytes.
const LONGEST_RUN: usize = 255;
const LINE: f32 = 40.0;
const PAGE: f32 = 0.9;

pub struct Bridge {
    root: kit::NodeId,
    shown: HashMap<kit::NodeId, kit::Node>,
    /// What has been called more than one thing.
    renamed: HashSet<kit::NodeId>,
    /// No platform's adapter offers custom actions yet, so each is a button of its own as well.
    buttons: HashMap<kit::NodeId, (NodeId, String)>,
    runs: HashMap<kit::NodeId, Run>,
    values: HashMap<kit::NodeId, Held>,
}

struct Run {
    field: NodeId,
    starts: Vec<usize>,
}

struct Held {
    editable: bool,
    actions: Vec<Named>,
    view: Point,
}

fn role(node: &AccessNode) -> kit::Role {
    match node.role {
        Role::Button => kit::Role::Button,
        Role::Checkbox => kit::Role::CheckBox,
        Role::Switch => kit::Role::Switch,
        Role::Slider => kit::Role::Slider,
        Role::TextInput if node.masked => kit::Role::PasswordInput,
        Role::TextInput if node.multiline => kit::Role::MultilineTextInput,
        Role::TextInput => kit::Role::TextInput,
        Role::Tab => kit::Role::Tab,
        Role::TabList => kit::Role::TabList,
        Role::TabPanel => kit::Role::TabPanel,
        Role::Menu => kit::Role::Menu,
        Role::MenuItem => kit::Role::MenuItem,
        Role::Dialog => kit::Role::Dialog,
        Role::List => kit::Role::List,
        Role::ListItem => kit::Role::ListItem,
        Role::Grid => kit::Role::Grid,
        Role::Row => kit::Role::Row,
        Role::Cell => CELL,
        Role::ColumnHeader => kit::Role::ColumnHeader,
        Role::RowHeader => kit::Role::RowHeader,
        Role::Heading => kit::Role::Heading,
        Role::Image => kit::Role::Image,
        Role::Label => kit::Role::Label,
        Role::Link => kit::Role::Link,
        Role::Radio => kit::Role::RadioButton,
        Role::RadioGroup => kit::Role::RadioGroup,
        Role::ComboBox if node.editable => kit::Role::EditableComboBox,
        Role::ComboBox => kit::Role::ComboBox,
        Role::ListBox => kit::Role::ListBox,
        Role::Choice => kit::Role::ListBoxOption,
        Role::SpinButton => kit::Role::SpinButton,
        Role::Tree => kit::Role::Tree,
        Role::TreeItem => kit::Role::TreeItem,
        Role::Progress => kit::Role::ProgressIndicator,
        Role::Meter => kit::Role::Meter,
        Role::Tooltip => kit::Role::Tooltip,
        Role::Alert => kit::Role::Alert,
        Role::Status => kit::Role::Status,
        Role::Log => kit::Role::Log,
        Role::Toolbar => kit::Role::Toolbar,
        Role::Figure => kit::Role::Figure,
        Role::Chart => kit::Role::GraphicsDocument,
        Role::Canvas => kit::Role::Canvas,
        Role::Document => kit::Role::Document,
        Role::Separator => kit::Role::Splitter,
        Role::ScrollArea => kit::Role::ScrollView,
        _ => kit::Role::Group,
    }
}

fn area(rect: &Rect) -> kit::Rect {
    let [left, top, right, bottom] = [rect.x, rect.y, rect.right(), rect.bottom()].map(f64::from);
    kit::Rect { x0: left, y0: top, x1: right, y1: bottom }
}

fn spoken(live: Live) -> Option<kit::Live> {
    match live {
        Live::Off => None,
        Live::Polite => Some(kit::Live::Polite),
        Live::Assertive => Some(kit::Live::Assertive),
    }
}

fn mapped(node: &AccessNode) -> kit::Node {
    let mut made = kit::Node::new(role(node));
    made.set_bounds(area(&node.whole));
    if node.role == Role::Label {
        made.set_value(node.name.clone());
    } else if !node.name.is_empty() {
        made.set_label(node.name.clone());
    }
    if let Some(words) = &node.description {
        made.set_description(words.clone());
    }
    if let Some(words) = node.placeholder.as_ref().filter(|words| **words != node.name) {
        made.set_placeholder(words.clone());
    }
    if let Some(key) = &node.key {
        made.set_author_id(key.clone());
    }
    let pressed = node.selected.filter(|_| node.role == Role::Button);
    if let Some(on) = node.checked.or(pressed) {
        made.set_toggled(if on { kit::Toggled::True } else { kit::Toggled::False });
    }
    if let Some(selected) = node.selected.filter(|_| pressed.is_none()) {
        made.set_selected(selected);
    }
    if let Some(expanded) = node.expanded {
        made.set_expanded(expanded);
        made.add_action(if expanded { kit::Action::Collapse } else { kit::Action::Expand });
    }
    if let Some(value) = node.value {
        made.set_numeric_value(value.into());
        if let Some(range) = node.range {
            let end = |end: f32| Some(f64::from(end)).filter(|end| end.is_finite());
            end(range.min).into_iter().for_each(|least| made.set_min_numeric_value(least));
            end(range.max).into_iter().for_each(|most| made.set_max_numeric_value(most));
            made.set_numeric_value_step(range.step.into());
        }
    }
    if let Some(words) = &node.value_text {
        made.set_value(words.clone());
    }
    if let Some(live) = spoken(node.live) {
        made.set_live(live);
    }
    if let Some(level) = node.level {
        made.set_level(level.saturating_sub(1));
    }
    if let Some((position, of)) = node.position {
        made.set_position_in_set(position.saturating_sub(1));
        made.set_size_of_set(of);
    }
    if let Some((rows, columns)) = node.extent {
        if node.role == Role::Grid {
            made.set_row_count(rows);
            made.set_column_count(columns);
        } else {
            made.set_size_of_set(rows);
        }
    }
    if let Some((row, column)) = node.cell.filter(|_| node.position.is_none()) {
        made.set_row_index(row);
        made.set_column_index(column);
    }
    if node.modal {
        made.set_modal();
    }
    if node.disabled {
        made.set_disabled();
        return made;
    }
    if let Some(scrolling) = &node.scrolling {
        made.set_clips_children();
        made.set_scroll_x(scrolling.offset.x.into());
        made.set_scroll_x_min(0.0);
        made.set_scroll_x_max(scrolling.furthest.x.into());
        made.set_scroll_y(scrolling.offset.y.into());
        made.set_scroll_y_min(0.0);
        made.set_scroll_y_max(scrolling.furthest.y.into());
        made.add_action(kit::Action::SetScrollOffset);
        if scrolling.furthest.y > 0.0 {
            made.add_action(kit::Action::ScrollUp);
            made.add_action(kit::Action::ScrollDown);
        }
        if scrolling.furthest.x > 0.0 {
            made.add_action(kit::Action::ScrollLeft);
            made.add_action(kit::Action::ScrollRight);
        }
    }
    made.add_action(kit::Action::ScrollIntoView);
    if node.pressable {
        made.add_action(kit::Action::Click);
    }
    if node.focusable {
        made.add_action(kit::Action::Focus);
    }
    if node.adjustable {
        made.add_action(kit::Action::Increment);
        made.add_action(kit::Action::Decrement);
        made.add_action(kit::Action::SetValue);
    }
    if node.has_menu {
        made.add_action(kit::Action::ShowContextMenu);
    }
    if node.editable {
        made.add_action(kit::Action::SetValue);
        made.add_action(kit::Action::ReplaceSelectedText);
    } else if node.role == Role::TextInput {
        made.set_read_only();
    }
    if !node.actions.is_empty() {
        made.add_action(kit::Action::CustomAction);
        let named = |(id, action): (usize, &Named)| custom(id as i32, worded(action));
        made.set_custom_actions(node.actions.iter().enumerate().map(named).collect::<Vec<_>>());
    }
    made
}

fn called(node: &kit::Node) -> Option<&str> {
    if node.role() == kit::Role::Label { node.value() } else { node.label() }
}

fn worded(action: &Named) -> String {
    let name = action.name.replace(['_', '-'], " ");
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// A line's letters in the order they're read, and whatever ends the line, which takes no room.
fn characters(field: &TextLayout, line: usize) -> Vec<Letter> {
    let shown = &field.lines[line];
    let mut letters = shown.letters.clone();
    letters.sort_by_key(|letter| letter.part.start);
    let end = letters.last().map_or(shown.part.start, |letter| letter.part.end);
    let next = field.lines.get(line + 1).map_or(field.text.len(), |next| next.part.start);
    let rest = field.text.get(end..next.max(end)).unwrap_or_default();
    let (left, size, leftward) = (shown.along(end), shown.height, shown.leftward);
    letters.extend(rest.char_indices().map(|(at, letter)| {
        let start = end + at;
        Letter { part: start..start + letter.len_utf8(), left, width: 0.0, size, leftward }
    }));
    letters
}

fn run_id(field: NodeId, run: usize) -> kit::NodeId {
    kit::NodeId(field.keyed("\u{0}run").indexed(run).0)
}

impl Bridge {
    pub fn new(root: u64) -> Bridge {
        Bridge {
            root: kit::NodeId(root),
            shown: HashMap::new(),
            renamed: HashSet::new(),
            buttons: HashMap::new(),
            runs: HashMap::new(),
            values: HashMap::new(),
        }
    }

    pub fn forget(&mut self) {
        self.shown.clear();
    }

    /// What's called now each thing that was called something else before, as a clock is.
    pub fn renamed(&self) -> impl Iterator<Item = &str> {
        self.renamed.iter().filter_map(|id| called(self.shown.get(id)?))
    }

    pub fn update<M: Clone + 'static>(&mut self, ui: &mut Ui<M>, title: &str, scale: f32) -> kit::TreeUpdate {
        let tree = ui.access_tree();
        // Nothing behind something modal is there to wander into, but it still announces.
        let mut kept: Vec<bool> = tree.iter().map(|node| !node.blocked || node.live != Live::Off).collect();
        for index in (0..tree.len()).rev() {
            if let Some(parent) = tree[index].parent.filter(|_| kept[index]) {
                kept[parent] = true;
            }
        }
        self.buttons.clear();
        self.runs.clear();
        self.values.clear();
        let mut children: Vec<Vec<kit::NodeId>> = vec![Vec::new(); tree.len()];
        let mut top = Vec::new();
        let mut made: Vec<(kit::NodeId, kit::Node)> = Vec::new();
        let mut focus = self.root;
        for (index, node) in tree.iter().enumerate().filter(|(index, _)| kept[*index]) {
            let id = kit::NodeId(node.id.0);
            let mut mine = match node.blocked && node.live == Live::Off {
                true => kit::Node::new(kit::Role::GenericContainer),
                false => mapped(node),
            };
            if node.focused {
                focus = id;
            }
            if matches!(node.role, Role::TextInput | Role::ComboBox | Role::SpinButton)
                && let Some(field) = ui.text_layout(node.id)
            {
                self.write(&mut mine, node, &field, &mut children[index], &mut made);
            }
            let view = node
                .scrolling
                .map_or(Point::new(LINE, LINE), |scrolling| Point::new(scrolling.view.width, scrolling.view.height));
            self.values.insert(id, Held { editable: node.editable, actions: node.actions.clone(), view });
            let holds = node.role.is_container() || matches!(node.role, Role::ListItem | Role::Cell | Role::Row);
            let siblings = match node.parent {
                Some(parent) => &mut children[parent],
                None => &mut top,
            };
            siblings.push(id);
            for action in node.actions.iter().filter(|_| !node.disabled && !node.blocked) {
                let button = kit::NodeId(node.id.keyed("\u{0}action").keyed(&action.name).0);
                if holds {
                    children[index].push(button);
                } else {
                    match node.parent {
                        Some(parent) => children[parent].push(button),
                        None => top.push(button),
                    }
                }
                made.push((button, named_button(node, action)));
                self.buttons.insert(button, (node.id, action.name.to_string()));
            }
            made.push((id, mine));
        }
        let places: HashMap<kit::NodeId, usize> =
            tree.iter().enumerate().map(|(index, node)| (kit::NodeId(node.id.0), index)).collect();
        for (id, node) in &mut made {
            if let Some(index) = places.get(id) {
                let inside = std::mem::take(&mut children[*index]);
                // What's in a label isn't gone into.
                if node.role() == kit::Role::Label && !inside.is_empty() {
                    node.set_role(kit::Role::Paragraph);
                }
                node.set_children(inside);
            }
        }
        let mut window = kit::Node::new(kit::Role::Window);
        window.set_label(title);
        window.set_children(top);
        window.set_transform(kit::Affine::scale(scale.into()));
        made.push((self.root, window));
        self.changed(made, focus)
    }

    fn changed(&mut self, made: Vec<(kit::NodeId, kit::Node)>, focus: kit::NodeId) -> kit::TreeUpdate {
        let fresh = self.shown.is_empty();
        let mut shown = HashMap::with_capacity(made.len());
        let mut nodes = Vec::new();
        for (id, node) in made {
            if self.shown.get(&id).is_some_and(|before| called(before) != called(&node)) {
                self.renamed.insert(id);
            }
            if self.shown.get(&id) != Some(&node) {
                nodes.push((id, node.clone()));
            }
            shown.insert(id, node);
        }
        self.shown = shown;
        self.renamed.retain(|id| self.shown.contains_key(id));
        update(nodes, fresh.then_some(self.root), focus)
    }

    fn write(
        &mut self,
        mine: &mut kit::Node,
        node: &AccessNode,
        field: &TextLayout,
        inside: &mut Vec<kit::NodeId>,
        made: &mut Vec<(kit::NodeId, kit::Node)>,
    ) {
        let mut ends = [None; 2];
        for line in 0..field.lines.len() {
            let letters = characters(field, line);
            let shown = &field.lines[line];
            let larger = |shown: f32, laid_out: f32| if laid_out > 0.0 { shown / laid_out } else { 1.0 };
            let wide = larger(field.shown.width, field.area.width);
            let tall = larger(field.shown.height, field.area.height);
            let (left, top) = (field.shown.x, field.shown.y + shown.top * tall);
            // A run is all read the same way.
            let turns = letters.chunk_by(|one, other| one.leftward == other.leftward);
            let mut parts: Vec<&[Letter]> = turns.flat_map(|turn| turn.chunks(LONGEST_RUN)).collect();
            if parts.is_empty() {
                parts.push(&[]);
            }
            for part in parts {
                let bytes = match (part.first(), part.last()) {
                    (Some(first), Some(last)) => first.part.start..last.part.end,
                    _ => shown.part.clone(),
                };
                let leftward = part.first().map_or(shown.leftward, |letter| letter.leftward);
                let start = part.iter().map(|letter| letter.left).reduce(f32::min).unwrap_or(shown.empty_at);
                let end = part.iter().map(Letter::right).reduce(f32::max).unwrap_or(start);
                let id = run_id(node.id, inside.len());
                let mut run = kit::Node::new(kit::Role::TextRun);
                run.set_value(field.text.get(bytes.clone()).unwrap_or_default());
                run.set_text_direction(match leftward {
                    true => kit::TextDirection::RightToLeft,
                    false => kit::TextDirection::LeftToRight,
                });
                run.set_bounds(area(&Rect::new(left + start * wide, top, (end - start) * wide, shown.height * tall)));
                let lengths: Vec<u8> =
                    part.iter().map(|letter| letter.part.len().min(u8::MAX as usize) as u8).collect();
                // Along the way it's read.
                let along =
                    |letter: &Letter| (if leftward { end - letter.right() } else { letter.left - start }) * wide;
                run.set_character_positions(part.iter().map(along).collect::<Vec<f32>>());
                run.set_character_widths(part.iter().map(|letter| letter.width * wide).collect::<Vec<f32>>());
                let blank = |letter: &Letter| {
                    field.text.get(letter.part.clone()).is_some_and(|letter| letter.trim().is_empty())
                };
                let starts = part.iter().enumerate().filter(|(at, letter)| {
                    let after_space = *at == 0 || blank(&part[at - 1]);
                    after_space && !blank(letter)
                });
                set_words(&mut run, starts.map(|(at, _)| at as u8).collect(), lengths.len());
                run.set_character_lengths(lengths);
                for (end, wanted) in ends.iter_mut().zip([field.anchor, field.caret]) {
                    // Where one line gives way to the next, the caret is at the start of the next.
                    if wanted >= bytes.start && wanted <= bytes.end {
                        let index = part.iter().position(|letter| letter.part.start >= wanted).unwrap_or(part.len());
                        *end = Some(kit::TextPosition { node: id, character_index: index });
                    }
                }
                let starts = part.iter().map(|letter| letter.part.start).chain([bytes.end]).collect();
                self.runs.insert(id, Run { field: node.id, starts });
                inside.push(id);
                made.push((id, run));
            }
        }
        if let [Some(anchor), Some(focus)] = ends {
            mine.set_text_selection(kit::TextSelection { anchor, focus });
            if !node.disabled {
                mine.add_action(kit::Action::SetTextSelection);
            }
        }
    }

    pub fn requested(&self, request: &kit::ActionRequest) -> Option<(NodeId, AccessAction)> {
        let asked = target(request);
        if let Some((node, name)) = self.buttons.get(&asked) {
            let presses = request.action == kit::Action::Click;
            return presses.then(|| (*node, AccessAction::Named(name.clone())));
        }
        if let Some(run) = self.runs.get(&asked) {
            let looks = request.action == kit::Action::ScrollIntoView;
            return looks.then_some((run.field, AccessAction::ScrollIntoView));
        }
        let held = self.values.get(&asked)?;
        let by = |across: f32, down: f32| {
            let amount = match &request.data {
                Some(kit::ActionData::ScrollUnit(kit::ScrollUnit::Item)) => Point::new(LINE, LINE),
                _ => Point::new(held.view.x * PAGE, held.view.y * PAGE),
            };
            AccessAction::ScrollBy(Point::new(amount.x * across, amount.y * down))
        };
        let action = match (request.action, &request.data) {
            (kit::Action::Click, _) => AccessAction::Activate,
            (kit::Action::Focus, _) => AccessAction::Focus,
            (kit::Action::Expand, _) => AccessAction::Expand,
            (kit::Action::Collapse, _) => AccessAction::Collapse,
            (kit::Action::Increment, _) => AccessAction::Increment,
            (kit::Action::Decrement, _) => AccessAction::Decrement,
            (kit::Action::ScrollIntoView, _) => AccessAction::ScrollIntoView,
            (kit::Action::ShowContextMenu, _) => AccessAction::OpenMenu,
            (kit::Action::ScrollUp, _) => by(0.0, -1.0),
            (kit::Action::ScrollDown, _) => by(0.0, 1.0),
            (kit::Action::ScrollLeft, _) => by(-1.0, 0.0),
            (kit::Action::ScrollRight, _) => by(1.0, 0.0),
            (kit::Action::SetValue, Some(kit::ActionData::Value(words))) if held.editable => {
                AccessAction::SetText(words.to_string())
            }
            (kit::Action::SetValue, Some(kit::ActionData::Value(words))) => {
                AccessAction::SetValue(words.trim().parse().ok()?)
            }
            (kit::Action::SetValue, Some(kit::ActionData::NumericValue(value))) => {
                AccessAction::SetValue(*value as f32)
            }
            (kit::Action::ReplaceSelectedText, Some(kit::ActionData::Value(words))) => {
                AccessAction::ReplaceSelection(words.to_string())
            }
            (kit::Action::SetScrollOffset, Some(kit::ActionData::SetScrollOffset(place))) => {
                AccessAction::ScrollTo(Point::new(place.x as f32, place.y as f32))
            }
            (kit::Action::SetTextSelection, Some(kit::ActionData::SetTextSelection(chosen))) => {
                let at = |place: &kit::TextPosition| {
                    self.runs.get(&place.node).and_then(|run| run.starts.get(place.character_index)).copied()
                };
                AccessAction::Select { anchor: at(&chosen.anchor)?, caret: at(&chosen.focus)? }
            }
            (kit::Action::CustomAction, Some(kit::ActionData::CustomAction(place))) => {
                let named = held.actions.get(usize::try_from(*place).ok()?)?;
                AccessAction::Named(named.name.to_string())
            }
            _ => return None,
        };
        Some((NodeId(asked.0), action))
    }
}

fn named_button(node: &AccessNode, action: &Named) -> kit::Node {
    let mut button = kit::Node::new(kit::Role::Button);
    let name = worded(action);
    button.set_label(if node.name.is_empty() { name } else { format!("{name}, {}", node.name) });
    button.set_description(action.description.to_string());
    // Over all of it, it would be what's found there in place of the element.
    let edge = Rect::new(node.whole.x, node.whole.bottom() - 1.0, node.whole.width, 1.0);
    button.set_bounds(area(&edge));
    button.add_action(kit::Action::Click);
    button.add_action(kit::Action::ScrollIntoView);
    button
}
