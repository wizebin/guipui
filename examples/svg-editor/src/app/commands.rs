use guipui::event::{Key as Press, Shortcut};
use guipui::file::File;
use kurbo::Vec2;

use super::{App, Dialog, Then, Tool};
use crate::operate::arrange::{self, Side, Step};
use crate::operate::details::{Details, set_hidden};
use crate::operate::exchange::{Landing, export, import};
use crate::operate::masking::{Through, mask, release};
use crate::operate::shapes::convert_to_path;
use crate::operate::{Refusal, Spot};
use crate::path::SegmentKind;
use crate::platform::BROWSER;
use crate::shape::Kind;

const COPY_STEP: f64 = 10.0;
const SVG: &str = "image/svg+xml";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    New,
    Open,
    Import,
    Save,
    SaveAs,
    SaveSelection,
    Close,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Delete,
    SelectAll,
    SelectNone,
    Group,
    Ungroup,
    Mask,
    Clip,
    ReleaseMask,
    ToFront,
    Forward,
    Backward,
    ToBack,
    Hide,
    ShowAll,
    ConvertToPath,
    FlipAcross,
    FlipDown,
    Align(Side),
    ZoomIn,
    ZoomOut,
    ZoomActual,
    ZoomPage,
    ZoomSelection,
    Snapping,
    Grid,
    Theme,
    PageSize,
    Shortcuts,
    SmoothPoints,
    SharpenPoints,
    DeletePoints,
    Segment(SegmentKind),
    ToggleClosed,
}

impl Command {
    pub fn name(self) -> String {
        let words = self.label().trim_end_matches('…').to_lowercase();
        format!("menu_{}", words.replace(' ', "_"))
    }

    pub fn label(self) -> &'static str {
        match self {
            Command::New => "New",
            Command::Open => "Open…",
            Command::Import => "Import into drawing…",
            Command::Save => "Save",
            Command::SaveAs => "Save as…",
            Command::SaveSelection => "Save selection as…",
            Command::Close => "Close window",
            Command::Undo => "Undo",
            Command::Redo => "Redo",
            Command::Cut => "Cut",
            Command::Copy => "Copy",
            Command::Paste => "Paste",
            Command::Duplicate => "Duplicate",
            Command::Delete => "Delete",
            Command::SelectAll => "Select all",
            Command::SelectNone => "Select none",
            Command::Group => "Group",
            Command::Ungroup => "Ungroup",
            Command::Mask => "Mask with top shape",
            Command::Clip => "Clip to top shape",
            Command::ReleaseMask => "Release mask",
            Command::ToFront => "Bring to front",
            Command::Forward => "Bring forward",
            Command::Backward => "Send backward",
            Command::ToBack => "Send to back",
            Command::Hide => "Hide",
            Command::ShowAll => "Show all hidden",
            Command::ConvertToPath => "Convert to path",
            Command::FlipAcross => "Flip horizontally",
            Command::FlipDown => "Flip vertically",
            Command::Align(Side::Left) => "Align left",
            Command::Align(Side::Center) => "Align centre",
            Command::Align(Side::Right) => "Align right",
            Command::Align(Side::Top) => "Align top",
            Command::Align(Side::Middle) => "Align middle",
            Command::Align(Side::Bottom) => "Align bottom",
            Command::ZoomIn => "Zoom in",
            Command::ZoomOut => "Zoom out",
            Command::ZoomActual => "Actual size",
            Command::ZoomPage => "Fit page",
            Command::ZoomSelection => "Fit selection",
            Command::Grid => "Show grid",
            Command::Snapping => "Snap to shapes and page",
            Command::Theme => "Dark interface",
            Command::PageSize => "Page size…",
            Command::Shortcuts => "Keyboard shortcuts…",
            Command::SmoothPoints => "Smooth",
            Command::SharpenPoints => "Corner",
            Command::DeletePoints => "Delete points",
            Command::Segment(SegmentKind::Line) => "Line",
            Command::Segment(SegmentKind::Curve) => "Curve",
            Command::Segment(SegmentKind::Arc) => "Arc",
            Command::ToggleClosed => "Close or open path",
        }
    }

    fn chord(self) -> Option<(char, bool)> {
        Some(match self {
            // A browser keeps this one for its own windows.
            Command::New if !BROWSER => ('n', false),
            Command::Open => ('o', false),
            Command::Import => ('i', false),
            Command::Save => ('s', false),
            Command::SaveAs => ('s', true),
            Command::SaveSelection => ('e', false),
            Command::Close => ('w', false),
            Command::Undo => ('z', false),
            Command::Redo => ('z', true),
            Command::Cut => ('x', false),
            Command::Copy => ('c', false),
            Command::Paste => ('v', false),
            Command::Duplicate => ('d', false),
            Command::SelectAll => ('a', false),
            Command::SelectNone => ('a', true),
            Command::Group => ('g', false),
            Command::Ungroup => ('g', true),
            Command::Mask => ('m', true),
            Command::ToFront => (']', true),
            Command::Forward => (']', false),
            Command::Backward => ('[', false),
            Command::ToBack => ('[', true),
            Command::Hide => ('h', true),
            Command::Grid => ('\'', false),
            Command::ZoomIn => ('=', false),
            Command::ZoomOut => ('-', false),
            Command::ZoomActual => ('0', false),
            Command::ZoomPage => ('1', false),
            Command::ZoomSelection => ('2', false),
            _ => return None,
        })
    }

    pub fn shortcut(self) -> Option<Shortcut> {
        let (letter, shift) = self.chord()?;
        let shortcut = Shortcut::main(Press::Character(letter));
        Some(if shift { shortcut.shift() } else { shortcut })
    }

    pub fn also(self) -> Option<Shortcut> {
        match self {
            Command::ZoomIn => Some(Shortcut::main(Press::Character('+'))),
            Command::Redo => Some(Shortcut::main(Press::Character('y'))),
            _ => None,
        }
    }
}

impl App {
    pub fn can(&self, command: Command) -> bool {
        let chosen = self.editor.selection();
        let any = !chosen.is_empty();
        let points = !self.nodes.chosen.is_empty();
        match command {
            Command::Undo => self.editor.undo_label().is_some(),
            Command::Redo => self.editor.redo_label().is_some(),
            Command::Cut
            | Command::Copy
            | Command::Duplicate
            | Command::Delete
            | Command::SelectNone
            | Command::Group
            | Command::ToFront
            | Command::Forward
            | Command::Backward
            | Command::ToBack
            | Command::Hide
            | Command::FlipAcross
            | Command::FlipDown
            | Command::Align(_)
            | Command::ZoomSelection
            | Command::SaveSelection => any,
            Command::Mask | Command::Clip => chosen.len() > 1,
            Command::Ungroup => self.chosen_kinds().any(|kind| kind == Kind::Group),
            Command::ReleaseMask => self.masked,
            Command::ConvertToPath => self.chosen_kinds().any(|kind| kind.is_basic() && kind != Kind::Path),
            Command::ShowAll => self.scene.items.iter().any(|item| item.hidden),
            Command::SmoothPoints | Command::SharpenPoints | Command::DeletePoints => points,
            Command::Segment(_) => self.nodes.segment.is_some(),
            _ => true,
        }
    }

    fn chosen_kinds(&self) -> impl Iterator<Item = Kind> {
        self.editor.selection().iter().filter_map(|key| self.scene.item(*key)).map(|item| item.kind)
    }

    pub fn command(&mut self, command: Command) {
        if !self.can(command) {
            return;
        }
        let chosen = self.editor.selection().to_vec();
        let done = match command {
            Command::New => return self.guard(Then::New),
            Command::Open => return self.guard(Then::Open),
            Command::Close => return self.guard(Then::Close),
            Command::Import => return self.ask_import(),
            Command::Save => return self.save(),
            Command::SaveAs => return self.save_as(),
            Command::SaveSelection => return self.save_selection(),
            Command::Undo | Command::Redo => {
                self.step_back(command == Command::Redo);
                return;
            }
            Command::Cut => self.copy().and_then(|()| self.delete()),
            Command::Copy => self.copy(),
            Command::Paste => self.paste(),
            Command::Duplicate => {
                let by = Vec2::new(COPY_STEP, COPY_STEP);
                let made = self.editor.perform("duplicate", |drawing| arrange::duplicate(drawing, &chosen, by));
                made.map(|made| self.editor.select(made))
            }
            Command::Delete if self.tool == Tool::Nodes && !self.nodes.chosen.is_empty() => self.delete_points(),
            Command::Delete => self.delete(),
            Command::DeletePoints => self.delete_points(),
            Command::SelectAll => {
                self.select_all();
                Ok(())
            }
            Command::SelectNone => {
                self.scope = None;
                self.editor.select([]);
                Ok(())
            }
            Command::Group => {
                let made =
                    self.editor.perform("group", |drawing| arrange::group(drawing, &chosen, &Details::default()));
                made.map(|made| self.editor.select([made]))
            }
            Command::Ungroup => {
                let groups: Vec<_> = chosen
                    .iter()
                    .copied()
                    .filter(|key| self.scene.item(*key).is_some_and(|item| item.kind == Kind::Group))
                    .collect();
                let freed = self.editor.perform("ungroup", |drawing| {
                    let mut freed = Vec::new();
                    for group in groups {
                        freed.extend(arrange::ungroup(drawing, group)?);
                    }
                    Ok(freed)
                });
                freed.map(|freed| self.editor.select(freed))
            }
            Command::Mask => self.mask(Through::Light),
            Command::Clip => self.mask(Through::Outline),
            Command::ReleaseMask => {
                let freed = self.editor.perform("release mask", |drawing| {
                    let mut freed = Vec::new();
                    for key in &chosen {
                        freed.extend(release(drawing, *key)?);
                    }
                    Ok(freed)
                });
                freed.map(|freed| self.editor.select(freed))
            }
            Command::ToFront => self.reorder(Step::ToFront),
            Command::Forward => self.reorder(Step::Forward),
            Command::Backward => self.reorder(Step::Backward),
            Command::ToBack => self.reorder(Step::ToBack),
            Command::Hide => {
                let hid = self.editor.perform("hide", |drawing| set_hidden(drawing, &chosen, true));
                hid.map(|()| self.editor.select([]))
            }
            Command::ShowAll => {
                let hidden: Vec<_> = self.scene.items.iter().filter(|item| item.hidden).map(|item| item.key).collect();
                self.editor.perform("show all", |drawing| {
                    // One at a time, since showing a group says nothing about what's hidden inside it.
                    hidden.iter().try_for_each(|key| set_hidden(drawing, &[*key], false))
                })
            }
            Command::ConvertToPath => {
                let kinds: Vec<_> = chosen.iter().filter_map(|key| self.scene.item(*key)).collect();
                let shapes: Vec<_> = kinds.iter().filter(|item| item.kind.is_basic()).map(|item| item.key).collect();
                self.editor.perform("convert to path", |drawing| {
                    shapes.iter().try_for_each(|key| convert_to_path(drawing, *key))
                })
            }
            Command::FlipAcross => self.editor.perform("flip", |drawing| arrange::flip(drawing, &chosen, true)),
            Command::FlipDown => self.editor.perform("flip", |drawing| arrange::flip(drawing, &chosen, false)),
            Command::Align(side) => self.editor.perform("align", |drawing| arrange::align(drawing, &chosen, side)),
            Command::ZoomIn => return self.zoom_middle(self.camera.step(true)),
            Command::ZoomOut => return self.zoom_middle(self.camera.step(false)),
            Command::ZoomActual => return self.zoom_middle(1.0),
            Command::ZoomPage => {
                self.camera.show(self.editor.drawing.document().page(), self.canvas.size());
                Ok(())
            }
            Command::ZoomSelection => {
                if let Some(bounds) = self.scene.bounds_of(&chosen) {
                    self.camera.show(bounds, self.canvas.size());
                }
                Ok(())
            }
            Command::Grid => {
                self.grid = !self.grid;
                Ok(())
            }
            Command::Snapping => {
                self.snapping = !self.snapping;
                Ok(())
            }
            Command::Theme => {
                self.dark = !self.dark;
                Ok(())
            }
            Command::PageSize => {
                self.dialog = Some(Dialog::PageSize);
                Ok(())
            }
            Command::Shortcuts => {
                self.dialog = Some(Dialog::Shortcuts);
                Ok(())
            }
            Command::SmoothPoints => self.reshape("smooth points", |points, chosen, _| {
                chosen.iter().rev().for_each(|anchor| points.smooth(*anchor));
            }),
            Command::SharpenPoints => self.reshape("sharpen points", |points, chosen, _| {
                chosen.iter().rev().for_each(|anchor| points.sharpen(*anchor));
            }),
            Command::Segment(kind) => self.reshape("change segment", |points, _, segment| {
                segment.into_iter().for_each(|segment| points.convert(segment, kind));
            }),
            Command::ToggleClosed => self.reshape("close or open path", |points, _, _| {
                points.set_closed(!points.is_closed());
            }),
        };
        self.report(done);
    }

    fn mask(&mut self, through: Through) -> Result<(), Refusal> {
        let mut chosen = self.editor.selection().to_vec();
        let Some(shape) = chosen.pop() else { return Ok(()) };
        let label = if through == Through::Light { "mask" } else { "clip" };
        let made = self.editor.perform(label, |drawing| mask(drawing, &chosen, shape, through))?;
        self.editor.select([made]);
        Ok(())
    }

    fn reorder(&mut self, step: Step) -> Result<(), Refusal> {
        let chosen = self.editor.selection().to_vec();
        self.editor.perform("change order", |drawing| arrange::reorder(drawing, &chosen, step))
    }

    fn delete(&mut self) -> Result<(), Refusal> {
        let chosen = self.editor.selection().to_vec();
        self.editor.perform("delete", |drawing| arrange::delete(drawing, &chosen))
    }

    fn select_all(&mut self) {
        if self.tool == Tool::Nodes
            && let Some(edited) = self.edited_points()
        {
            self.nodes.chosen = edited.points.anchors().into_iter().map(|(anchor, _)| anchor).collect();
            return;
        }
        let scope = self.scope;
        let inside = self.scene.items.iter().filter(|item| self.scene.parent(item.key) == scope && !item.hidden);
        let keys: Vec<_> = inside.map(|item| item.key).collect();
        self.editor.select(keys);
    }

    fn copy(&mut self) -> Result<(), Refusal> {
        let chosen = self.editor.selection().to_vec();
        let text = export(&mut self.editor.drawing, &chosen)?;
        self.clipboard.write_kinds(&text, &[(SVG, text.as_bytes())]);
        self.pastes = 0;
        Ok(())
    }

    fn paste(&mut self) -> Result<(), Refusal> {
        let files = self.clipboard.read_files();
        if !files.is_empty() {
            files.into_iter().for_each(|path| self.import_file(&File::at(path)));
            return Ok(());
        }
        let picture = self.clipboard.read_kind(SVG).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let text = picture.or_else(|| self.clipboard.read_clipboard()).unwrap_or_default();
        if !text.contains("<svg") && !text.contains(":svg") {
            return Err(Refusal::Unsuitable("There's no SVG on the clipboard to paste"));
        }
        let by = COPY_STEP * self.pastes as f64;
        let spot = Spot { parent: self.scope, ..Spot::default() };
        let landing = Landing::AsWritten(Vec2::new(by, by));
        let showing = self.showing();
        let made = self.editor.perform("paste", |drawing| {
            let made = import(drawing, &text, spot, &landing, None)?;
            let bounds = arrange::bounds(&drawing.scene(), &made).ok();
            if let Some(bounds) = bounds.filter(|bounds| !bounds.overlaps(showing)) {
                arrange::move_by(drawing, &made, showing.center() - bounds.center())?;
            }
            Ok(made)
        })?;
        self.pastes += 1;
        self.tool = Tool::Select;
        self.editor.select(made);
        Ok(())
    }

    pub(super) fn step_back(&mut self, forward: bool) -> Option<String> {
        let label = if forward { self.editor.redo() } else { self.editor.undo() };
        self.nodes.clear();
        if let Some(label) = &label {
            self.say(format!("{} {label}", if forward { "Redid" } else { "Undid" }));
        }
        label
    }
}
