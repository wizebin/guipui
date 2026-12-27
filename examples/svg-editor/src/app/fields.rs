use kurbo::{Rect, Vec2};

use super::App;
use crate::gradient::{Gradient, Stop, Sweep};
use crate::operate::Outcome;
use crate::operate::arrange::{fit, rotate, set_page};
use crate::operate::details::{describe, note, rename, set_id};
use crate::operate::painting::{
    Cap, Channel, Coat, Join, coat, coat_of, set_cap, set_dashes, set_join, set_opacity, set_stroke_width,
};
use crate::operate::shapes::{set_number, set_points};
use crate::path::Segment;
use crate::shape::Kind;
use crate::style::resolved;
use crate::values::{Ink, length};
use crate::xml::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Left,
    Top,
    Width,
    Height,
    Angle,
    Corner,
    Opacity,
    StrokeWidth,
    Sides,
    Tips,
    Inner,
    PointX,
    PointY,
    ArcWide,
    ArcTall,
    ArcTilt,
    PageWidth,
    PageHeight,
    Sweep(Channel),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Words {
    Name,
    Description,
    Id,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picking {
    pub channel: Channel,
    pub stop: Option<usize>,
    pub shade: [f64; 3],
}

pub const DASHES: [(&str, &[f64]); 4] =
    [("Solid", &[]), ("Dashed", &[4.0, 3.0]), ("Dotted", &[0.0, 2.0]), ("Mixed", &[4.0, 2.0, 0.0, 2.0])];

impl App {
    fn first_shape(&self) -> Option<Key> {
        let first = *self.editor.selection().first()?;
        self.scene.within(first).iter().find(|item| item.kind != Kind::Group).map(|item| item.key)
    }

    fn look(&self, key: Key, name: &str) -> Option<String> {
        let document = self.editor.drawing.document();
        resolved(&document.sheets, &document.trail(key), name)
    }

    pub fn coat(&self, channel: Channel) -> Option<Coat> {
        if self.editor.selection().is_empty() {
            return Some(match channel {
                Channel::Fill => self.style.fill.clone(),
                Channel::Stroke => self.style.stroke.clone(),
            });
        }
        coat_of(&self.editor.drawing, self.first_shape()?, channel).ok()
    }

    fn arc(&self) -> Option<(Vec2, f64)> {
        let edited = self.edited_points()?;
        match edited.points.segments.get(self.nodes.segment?)? {
            Segment::Arc { radii, rotation, .. } => Some((*radii, *rotation)),
            _ => None,
        }
    }

    pub fn field(&self, field: Field) -> Option<f64> {
        let selection = self.editor.selection();
        let bounds = || Some(self.chosen_bounds()? + self.sliding());
        let point = || {
            let mut chosen = self.nodes.chosen.iter();
            let (only, None) = (*chosen.next()?, chosen.next()) else { return None };
            let edited = self.edited_points()?;
            Some(edited.to_page * edited.points.segments.get(only)?.end()?)
        };
        let page = self.editor.drawing.document().page();
        Some(match field {
            Field::Left => bounds()?.x0,
            Field::Top => bounds()?.y0,
            Field::Width => bounds()?.width(),
            Field::Height => bounds()?.height(),
            Field::Angle => {
                let [only] = selection else { return None };
                let [across, down, ..] = self.scene.item(*only)?.to_page.as_coeffs();
                down.atan2(across).to_degrees()
            }
            Field::Corner => {
                let [only] = selection else { return None };
                self.scene.item(*only).filter(|item| item.kind == Kind::Rect)?;
                let element = self.editor.drawing.document().find(*only)?;
                element.get("rx").or(element.get("ry")).and_then(|corner| length(corner, page.width())).unwrap_or(0.0)
            }
            Field::Opacity => {
                let opacity = self.look(*selection.first()?, "opacity").and_then(|opacity| length(&opacity, 1.0));
                opacity.unwrap_or(1.0).clamp(0.0, 1.0) * 100.0
            }
            Field::StrokeWidth => match self.first_shape() {
                Some(shape) => {
                    self.look(shape, "stroke-width").and_then(|width| length(&width, page.width())).unwrap_or(1.0)
                }
                None => self.style.width,
            },
            Field::Sides => self.style.sides as f64,
            Field::Tips => self.style.tips as f64,
            Field::Inner => self.style.inner * 100.0,
            Field::PointX => point()?.x,
            Field::PointY => point()?.y,
            Field::ArcWide => self.arc()?.0.x,
            Field::ArcTall => self.arc()?.0.y,
            Field::ArcTilt => self.arc()?.1,
            Field::PageWidth => page.width(),
            Field::PageHeight => page.height(),
            Field::Sweep(channel) => match self.coat(channel)? {
                Coat::Gradient(Gradient { sweep: Sweep::Linear { from, to }, .. }) => (to - from).atan2().to_degrees(),
                _ => return None,
            },
        })
    }

    pub(super) fn set_field(&mut self, field: Field, value: f64) {
        if !value.is_finite() {
            return;
        }
        let done = self.try_field(field, value);
        self.report(done);
    }

    fn try_field(&mut self, field: Field, value: f64) -> Outcome<()> {
        let chosen = self.editor.selection().to_vec();
        let page = self.editor.drawing.document().page();
        let tag = format!("{field:?}");
        match field {
            Field::Left | Field::Top | Field::Width | Field::Height => {
                let Some(old) = self.chosen_bounds() else { return Ok(()) };
                let (origin, size) = (old.origin(), old.size());
                let to = match field {
                    Field::Left => Rect::from_origin_size((value, origin.y), size),
                    Field::Top => Rect::from_origin_size((origin.x, value), size),
                    Field::Width => Rect::from_origin_size(origin, (value, size.height)),
                    _ => Rect::from_origin_size(origin, (size.width, value)),
                };
                self.editor.adjust("change size or place", &tag, |drawing| fit(drawing, &chosen, to))
            }
            Field::Angle => {
                let turn = value - self.field(Field::Angle).unwrap_or(0.0);
                let middle = self.selection_frame().map(|frame| frame.to_page * frame.bounds.center());
                self.editor.adjust("rotate", &tag, |drawing| rotate(drawing, &chosen, turn, middle))
            }
            Field::Corner => self.editor.adjust("round corners", &tag, |drawing| {
                chosen.iter().try_for_each(|key| {
                    set_number(drawing, *key, "rx", value.max(0.0))?;
                    set_number(drawing, *key, "ry", value.max(0.0))
                })
            }),
            Field::Opacity => {
                let opacity = (value / 100.0).clamp(0.0, 1.0);
                self.editor.adjust("change opacity", &tag, |drawing| set_opacity(drawing, &chosen, opacity))
            }
            Field::StrokeWidth => {
                self.style.width = value.max(0.0);
                if chosen.is_empty() {
                    return Ok(());
                }
                self.editor.adjust("outline width", &tag, |drawing| set_stroke_width(drawing, &chosen, value.max(0.0)))
            }
            Field::Sides => {
                self.style.sides = value.clamp(3.0, 60.0) as usize;
                Ok(())
            }
            Field::Tips => {
                self.style.tips = value.clamp(3.0, 60.0) as usize;
                Ok(())
            }
            Field::Inner => {
                self.style.inner = (value / 100.0).clamp(0.05, 1.0);
                Ok(())
            }
            Field::PointX | Field::PointY => {
                let Some(old) = self.field(field) else { return Ok(()) };
                let by = value - old;
                self.nudge_points(if field == Field::PointX { Vec2::new(by, 0.0) } else { Vec2::new(0.0, by) })
            }
            Field::ArcWide | Field::ArcTall | Field::ArcTilt => {
                let (Some(edited), Some(at)) = (self.edited_points(), self.nodes.segment) else { return Ok(()) };
                let mut points = edited.points;
                if let Some(Segment::Arc { radii, rotation, .. }) = points.segments.get_mut(at) {
                    match field {
                        Field::ArcWide => radii.x = value.max(0.01),
                        Field::ArcTall => radii.y = value.max(0.01),
                        _ => *rotation = value,
                    }
                }
                self.editor.adjust("change arc", &tag, |drawing| set_points(drawing, edited.key, &points))
            }
            Field::PageWidth => self.editor.adjust("page size", "page", |it| set_page(it, value, page.height())),
            Field::PageHeight => self.editor.adjust("page size", "page", |it| set_page(it, page.width(), value)),
            Field::Sweep(channel) => {
                let Some(Coat::Gradient(mut gradient)) = self.coat(channel) else { return Ok(()) };
                if let Sweep::Linear { from, to } = gradient.sweep {
                    let (middle, half) = (from.midpoint(to), (to - from).hypot() / 2.0);
                    let along = Vec2::from_angle(value.to_radians()) * half;
                    gradient.sweep = Sweep::Linear { from: middle - along, to: middle + along };
                    self.paint(channel, &Coat::Gradient(gradient), "turn gradient");
                }
                Ok(())
            }
        }
    }

    pub fn words(&self, words: Words) -> Option<String> {
        let [only] = self.editor.selection() else { return None };
        let element = self.editor.drawing.document().find(*only)?;
        let found = match words {
            Words::Name => note(&element, "title"),
            Words::Description => note(&element, "desc"),
            Words::Id => element.id().map(str::to_owned),
        };
        Some(found.unwrap_or_default())
    }

    pub(super) fn set_words(&mut self, words: Words, text: &str) {
        let [only] = *self.editor.selection() else { return };
        if self.words(words).as_deref() == Some(text.trim()) {
            return;
        }
        let done = self.editor.perform("rename", |drawing| match words {
            Words::Name => rename(drawing, only, text),
            Words::Description => describe(drawing, only, text),
            Words::Id => set_id(drawing, only, text),
        });
        self.report(done);
    }

    pub(super) fn paint(&mut self, channel: Channel, with: &Coat, tag: &str) {
        match channel {
            Channel::Fill => self.style.fill = with.clone(),
            Channel::Stroke => self.style.stroke = with.clone(),
        }
        if !matches!(with, Coat::Gradient(_) | Coat::Solid(_)) {
            self.picking = None;
        }
        let chosen = self.editor.selection().to_vec();
        if chosen.is_empty() {
            return;
        }
        let label = if channel == Channel::Fill { "change fill" } else { "change outline" };
        let done =
            self.editor.adjust(label, &format!("{tag} {channel:?}"), |drawing| coat(drawing, &chosen, channel, with));
        self.report(done);
    }

    pub(super) fn switch_gradient(&mut self, channel: Channel, radial: bool) {
        let gradient = match self.coat(channel) {
            Some(Coat::Gradient(gradient)) if gradient.is_radial() == radial => return,
            Some(Coat::Gradient(gradient)) => gradient.switched(radial),
            Some(Coat::Solid(ink)) => Gradient::linear(ink, Ink::WHITE).switched(radial),
            _ => Gradient::linear(Ink::BLACK, Ink::WHITE).switched(radial),
        };
        self.picking = None;
        self.paint(channel, &Coat::Gradient(gradient), "switch");
    }

    pub(super) fn set_ink(&mut self, ink: Ink, shade: [f64; 3]) {
        let Some(picking) = &mut self.picking else { return };
        picking.shade = shade;
        let picking = *picking;
        match (self.coat(picking.channel), picking.stop) {
            (Some(Coat::Gradient(gradient)), Some(stop)) => {
                self.change_stop(picking.channel, gradient, stop, |it| it.ink = ink)
            }
            (_, None) => self.paint(picking.channel, &Coat::Solid(ink), "ink"),
            _ => {}
        }
    }

    fn change_stop(&mut self, channel: Channel, mut gradient: Gradient, stop: usize, change: impl FnOnce(&mut Stop)) {
        if let Some(found) = gradient.stops.get_mut(stop) {
            change(found);
            self.paint(channel, &Coat::Gradient(gradient), &format!("stop {stop}"));
        }
    }

    pub(super) fn move_stop(&mut self, channel: Channel, stop: usize, offset: f64) {
        let Some(Coat::Gradient(gradient)) = self.coat(channel) else { return };
        let beside = |place: Option<usize>, usual: f64| {
            place.and_then(|place| gradient.stops.get(place)).map_or(usual, |stop| stop.offset)
        };
        let (least, most) = (beside(stop.checked_sub(1), 0.0), beside(Some(stop + 1), 1.0));
        self.change_stop(channel, gradient, stop, |it| it.offset = offset.clamp(least, most.max(least)));
    }

    pub(super) fn add_stop(&mut self, channel: Channel) {
        let Some(Coat::Gradient(mut gradient)) = self.coat(channel) else { return };
        let gaps = gradient.stops.windows(2).enumerate();
        let widest = gaps.max_by(|(_, one), (_, other)| {
            (one[1].offset - one[0].offset).total_cmp(&(other[1].offset - other[0].offset))
        });
        let (at, offset) = widest
            .map_or((gradient.stops.len(), 1.0), |(index, pair)| (index + 1, (pair[0].offset + pair[1].offset) / 2.0));
        let ink = gradient.ink_at(offset);
        gradient.stops.insert(at, Stop { offset, ink });
        self.picking = None;
        self.paint(channel, &Coat::Gradient(gradient), "add stop");
    }

    pub(super) fn remove_stop(&mut self, channel: Channel, stop: usize) {
        let Some(Coat::Gradient(mut gradient)) = self.coat(channel) else { return };
        if gradient.stops.len() > 2 && stop < gradient.stops.len() {
            gradient.stops.remove(stop);
            self.picking = None;
            self.paint(channel, &Coat::Gradient(gradient), "remove stop");
        }
    }

    pub fn cap(&self) -> Option<usize> {
        let word = self.first_shape().and_then(|shape| self.look(shape, "stroke-linecap"));
        Cap::ALL.iter().position(|cap| cap.word() == word.as_deref().unwrap_or("butt"))
    }

    pub fn join(&self) -> Option<usize> {
        let word = self.first_shape().and_then(|shape| self.look(shape, "stroke-linejoin"));
        Join::ALL.iter().position(|join| join.word() == word.as_deref().unwrap_or("miter"))
    }

    pub fn dashes(&self) -> Option<usize> {
        let shape = self.first_shape()?;
        let written = self.look(shape, "stroke-dasharray").unwrap_or_else(|| "none".to_owned());
        let width = self.field(Field::StrokeWidth).filter(|width| *width > 0.0).unwrap_or(1.0);
        let own: Vec<f64> = written.split([' ', ',']).filter_map(|dash| length(dash, 1.0)).collect();
        DASHES.iter().position(|(_, dashes)| {
            dashes.len() == own.len() && dashes.iter().zip(&own).all(|(dash, own)| (dash * width - own).abs() < 0.01)
        })
    }

    pub(super) fn set_cap(&mut self, place: usize) {
        let (chosen, cap) = (self.editor.selection().to_vec(), Cap::ALL.get(place).copied());
        if let Some(cap) = cap {
            let done = self.editor.perform("outline ends", |drawing| set_cap(drawing, &chosen, cap));
            self.report(done);
        }
    }

    pub(super) fn set_join(&mut self, place: usize) {
        let (chosen, join) = (self.editor.selection().to_vec(), Join::ALL.get(place).copied());
        if let Some(join) = join {
            let done = self.editor.perform("outline corners", |drawing| set_join(drawing, &chosen, join));
            self.report(done);
        }
    }

    pub(super) fn set_dashes(&mut self, place: usize) {
        let chosen = self.editor.selection().to_vec();
        let width = self.field(Field::StrokeWidth).unwrap_or(1.0);
        let Some((name, dashes)) = DASHES.get(place) else { return };
        let dashes: Vec<f64> = dashes.iter().map(|dash| dash * width).collect();
        let done = self.editor.perform("dashes", |drawing| {
            // Dots are dashes of no length, which only show with round ends.
            if name.contains("ot") {
                set_cap(drawing, &chosen, Cap::Round)?;
            }
            set_dashes(drawing, &chosen, &dashes)
        });
        self.report(done);
    }
}
