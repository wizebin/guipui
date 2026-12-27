use guipui::command::{Command, Reply, Typed};
use guipui_macros::Typed;
use kurbo::{Point, Rect, Vec2};

use super::{App, Msg};
use crate::operate::arrange::{self, Side, Step};
use crate::operate::details::{Details, describe, rename};
use crate::operate::outline::Entry;
use crate::operate::painting::{Channel, Coat, coat, set_opacity, set_stroke_width};
use crate::operate::shapes::{Figure, Look, add_shape};
use crate::operate::{Order, Outcome, Refusal, Spot};
use crate::values::Ink;
use crate::xml::Key;

#[derive(Clone, Copy, Debug, PartialEq, Typed)]
pub struct Place {
    /// Across, from the left.
    pub x: f64,
    /// Down, from the top.
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Typed)]
pub enum Layer {
    /// Over everything else in its group.
    Front,
    /// Under everything else in its group.
    Back,
}

/// What every new shape can be given.
#[derive(Clone, Debug, PartialEq, Typed)]
pub struct Extras {
    /// A short name, shown in the layers panel.
    pub name: Option<String>,
    /// What it's a picture of, for people who can't see it.
    pub description: Option<String>,
    /// The id of the group to put it in. Without one it goes in the drawing itself.
    pub parent_group: Option<u64>,
    #[typed(default = Layer::Front)]
    pub layer: Layer,
    /// A CSS colour, or none. Without one it's painted as the person last chose.
    pub fill: Option<String>,
    /// The outline's colour, like fill.
    pub outline: Option<String>,
    #[typed(min = 0)]
    pub outline_width: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct AddTriangle {
    /// The middle of the box round it.
    pub position: Place,
    #[typed(min = 0, default = 100.0)]
    pub width: f64,
    #[typed(min = 0, default = 100.0)]
    pub height: f64,
    #[typed(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct AddRectangle {
    /// Its top left corner.
    pub position: Place,
    #[typed(min = 0)]
    pub width: f64,
    #[typed(min = 0)]
    pub height: f64,
    /// How round its corners are.
    #[typed(min = 0, default = 0.0)]
    pub corner_radius: f64,
    #[typed(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct AddEllipse {
    /// Its middle.
    pub position: Place,
    #[typed(min = 0)]
    pub width: f64,
    /// The same as the width if it's left out, which makes a circle.
    #[typed(min = 0)]
    pub height: Option<f64>,
    #[typed(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct AddLine {
    pub from: Place,
    pub to: Place,
    #[typed(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct AddPolygon {
    /// Its middle.
    pub position: Place,
    /// From the middle to a corner.
    #[typed(min = 0)]
    pub radius: f64,
    #[typed(min = 3, max = 200)]
    pub sides: u16,
    /// Clockwise. A corner points straight up at 0.
    #[typed(default = 0.0)]
    pub degrees: f64,
    #[typed(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct AddStar {
    /// Its middle.
    pub position: Place,
    /// From the middle to a tip.
    #[typed(min = 0)]
    pub radius: f64,
    #[typed(min = 2, max = 200, default = 5)]
    pub tips: u16,
    /// How far out the dents between the tips are, as a part of the radius.
    #[typed(min = 0.01, max = 1, default = 0.45)]
    pub inner: f64,
    /// Clockwise. A tip points straight up at 0.
    #[typed(default = 0.0)]
    pub degrees: f64,
    #[typed(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct AddPath {
    /// SVG path data, such as M10 10 L90 10 L50 80 Z.
    pub data: String,
    #[typed(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct Shapes {
    pub ids: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct MoveShapes {
    pub ids: Vec<u64>,
    /// How far to the right, or to the left if it's negative.
    #[typed(default = 0.0)]
    pub across: f64,
    /// How far down, or up if it's negative.
    #[typed(default = 0.0)]
    pub down: f64,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct FitShapes {
    pub ids: Vec<u64>,
    /// Where the box round them all goes.
    pub bounds: Bounds,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct RotateShapes {
    pub ids: Vec<u64>,
    /// Clockwise.
    pub degrees: f64,
    /// The point to turn about, which is the middle of them all if it's left out.
    pub about: Option<Place>,
}

#[derive(Clone, Copy, Debug, PartialEq, Typed)]
pub enum Edge {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct AlignShapes {
    pub ids: Vec<u64>,
    /// Center lines them up across, and middle lines them up down.
    pub edge: Edge,
}

#[derive(Clone, Copy, Debug, PartialEq, Typed)]
pub enum Shift {
    Front,
    Forward,
    Backward,
    Back,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct ReorderShapes {
    pub ids: Vec<u64>,
    pub to: Shift,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct MoveToGroup {
    pub ids: Vec<u64>,
    /// Without one they go in the drawing itself.
    pub parent_group: Option<u64>,
    #[typed(default = Layer::Front)]
    pub layer: Layer,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct PaintShapes {
    pub ids: Vec<u64>,
    /// A CSS colour, or none. Whatever is left out stays as it is.
    pub fill: Option<String>,
    pub outline: Option<String>,
    #[typed(min = 0)]
    pub outline_width: Option<f64>,
    #[typed(min = 0, max = 1)]
    pub opacity: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct DescribeShape {
    pub id: u64,
    /// Whatever is left out stays as it is, and empty words take it away.
    pub name: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct GroupShapes {
    pub ids: Vec<u64>,
    pub name: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct Ungroup {
    pub id: u64,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct SetPage {
    #[typed(min = 1)]
    pub width: f64,
    #[typed(min = 1)]
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Typed)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct Listed {
    pub id: u64,
    pub kind: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub group: Option<u64>,
    /// Without its outline's width.
    pub bounds: Option<Bounds>,
    pub fill: Option<String>,
    pub outline: Option<String>,
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct Contents {
    pub page: Bounds,
    pub selected: Vec<u64>,
    pub shapes: Vec<Listed>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Move(MoveShapes),
    Fit(FitShapes),
    Rotate(RotateShapes),
    Align(AlignShapes),
    Reorder(ReorderShapes),
    MoveToGroup(MoveToGroup),
    Paint(PaintShapes),
    Describe(DescribeShape),
    Delete(Shapes),
    SetPage(SetPage),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Add(Figure, Extras, Reply<u64>),
    Change(Change, Reply<()>),
    Duplicate(MoveShapes, Reply<Vec<u64>>),
    Group(GroupShapes, Reply<u64>),
    Ungroup(Ungroup, Reply<Vec<u64>>),
    Select(Shapes, Reply<Vec<u64>>),
    Step { forward: bool, reply: Reply<String> },
    List(Reply<Contents>),
    Source(Reply<String>),
}

impl Ask {
    fn refuse(&self, why: &str) {
        match self {
            Ask::Add(_, _, reply) | Ask::Group(_, reply) => reply.fail(why),
            Ask::Change(_, reply) => reply.fail(why),
            Ask::Duplicate(_, reply) | Ask::Ungroup(_, reply) | Ask::Select(_, reply) => reply.fail(why),
            Ask::Step { reply, .. } | Ask::Source(reply) => reply.fail(why),
            Ask::List(reply) => reply.fail(why),
        }
    }
}

fn point(place: Place) -> Point {
    Point::new(place.x, place.y)
}

fn from_top(degrees: f64) -> f64 {
    (degrees - 90.0).to_radians()
}

fn keys(ids: &[u64]) -> Vec<Key> {
    ids.iter().copied().map(Key).collect()
}

fn ids(keys: impl IntoIterator<Item = Key>) -> Vec<u64> {
    keys.into_iter().map(|key| key.0).collect()
}

fn read_coat(words: &str) -> Outcome<Coat> {
    match words.trim() {
        "none" | "transparent" => Ok(Coat::Bare),
        words => Ink::parse(words)
            .map(Coat::Solid)
            .ok_or(Refusal::Unsuitable("That isn't a colour. Try #3366cc, teal, rgb(51, 102, 204) or none")),
    }
}

fn tell_coat(coat: Coat) -> String {
    match coat {
        Coat::Bare => "none".to_owned(),
        Coat::Solid(ink) if ink.alpha < 1.0 => {
            format!("rgba({}, {}, {}, {})", ink.red, ink.green, ink.blue, ink.alpha)
        }
        Coat::Solid(ink) => ink.hex(),
        Coat::Gradient(_) => "a gradient".to_owned(),
        Coat::Other(value) => value,
    }
}

fn tell_bounds(area: Rect) -> Bounds {
    let short = |value: f64| (value * 100.0).round() / 100.0;
    Bounds { x: short(area.x0), y: short(area.y0), width: short(area.width()), height: short(area.height()) }
}

fn listed(entry: Entry) -> Listed {
    Listed {
        id: entry.key.0,
        kind: format!("{:?}", entry.kind).to_lowercase(),
        name: entry.name,
        description: entry.description,
        group: entry.parent.map(|parent| parent.0),
        bounds: entry.bounds.map(tell_bounds),
        fill: entry.fill.map(tell_coat),
        outline: entry.stroke.map(tell_coat),
        hidden: entry.hidden,
    }
}

fn spot(parent: Option<u64>, layer: Layer) -> Spot {
    let order = if layer == Layer::Front { Order::Front } else { Order::Back };
    Spot { parent: parent.map(Key), order }
}

impl From<AddTriangle> for Figure {
    fn from(wanted: AddTriangle) -> Figure {
        let (middle, half) = (point(wanted.position), Vec2::new(wanted.width / 2.0, wanted.height / 2.0));
        let corners = [middle - Vec2::new(0.0, half.y), middle + half, middle + Vec2::new(-half.x, half.y)];
        Figure::Triangle { corners }
    }
}

fn adding<Wanted>(name: &'static str, description: &'static str, figure: fn(Wanted) -> (Figure, Extras)) -> Command<Msg>
where
    Wanted: Typed + 'static,
{
    Command::new(name, description, move |wanted: Wanted, reply| {
        let (figure, extras) = figure(wanted);
        Msg::Ask(Ask::Add(figure, extras, reply))
    })
}

fn changing<Wanted>(name: &'static str, description: &'static str, change: fn(Wanted) -> Change) -> Command<Msg>
where
    Wanted: Typed + 'static,
{
    Command::new(name, description, move |wanted: Wanted, reply| Msg::Ask(Ask::Change(change(wanted), reply)))
}

fn adders() -> [Command<Msg>; 7] {
    [
        adding("add_triangle", "Adds a triangle pointing up, and answers with its id.", |wanted: AddTriangle| {
            let extras = wanted.extras.clone();
            (wanted.into(), extras)
        }),
        adding("add_rectangle", "Adds a rectangle and answers with its id.", |wanted: AddRectangle| {
            let corner = point(wanted.position);
            let area = Rect::from_origin_size(corner, (wanted.width, wanted.height));
            (Figure::Rectangle { area, corner: wanted.corner_radius }, wanted.extras)
        }),
        adding("add_ellipse", "Adds an ellipse or a circle and answers with its id.", |wanted: AddEllipse| {
            let radii = Vec2::new(wanted.width, wanted.height.unwrap_or(wanted.width)) / 2.0;
            (Figure::Ellipse { center: point(wanted.position), radii }, wanted.extras)
        }),
        adding("add_line", "Adds a straight line and answers with its id.", |wanted: AddLine| {
            (Figure::Line { from: point(wanted.from), to: point(wanted.to) }, wanted.extras)
        }),
        adding("add_polygon", "Adds a regular polygon and answers with its id.", |wanted: AddPolygon| {
            let (center, sides, turn) = (point(wanted.position), wanted.sides.into(), from_top(wanted.degrees));
            (Figure::Polygon { center, radius: wanted.radius, sides, turn }, wanted.extras)
        }),
        adding("add_star", "Adds a star and answers with its id.", |wanted: AddStar| {
            let (center, tips, turn) = (point(wanted.position), wanted.tips.into(), from_top(wanted.degrees));
            (Figure::Star { center, radius: wanted.radius, tips, inner: wanted.inner, turn }, wanted.extras)
        }),
        adding("add_path", "Adds any shape from SVG path data and answers with its id.", |wanted: AddPath| {
            (Figure::Path { data: wanted.data }, wanted.extras)
        }),
    ]
}

fn changers() -> [Command<Msg>; 10] {
    [
        changing("move_shapes", "Moves shapes and groups by a distance.", Change::Move),
        changing("fit_shapes", "Moves and stretches shapes together into a box.", Change::Fit),
        changing("rotate_shapes", "Turns shapes together.", Change::Rotate),
        changing("align_shapes", "Lines several shapes up with each other, or one with the page.", Change::Align),
        changing("reorder_shapes", "Moves shapes in front of or behind others in their group.", Change::Reorder),
        changing(
            "move_to_group",
            "Puts shapes in a group, or takes them out, without moving them.",
            Change::MoveToGroup,
        ),
        changing("paint_shapes", "Changes colours, outlines and opacity.", Change::Paint),
        changing("describe_shape", "Changes a shape's name and description.", Change::Describe),
        changing("delete_shapes", "Deletes shapes and groups. Undo brings them back.", Change::Delete),
        changing("set_page_size", "Changes the size of the page.", Change::SetPage),
    ]
}

pub fn commands(app: &App) -> Vec<Command<Msg>> {
    let step = |forward: bool| move |(): (), reply| Msg::Ask(Ask::Step { forward, reply });
    let editor = &app.editor;
    let others = [
        Command::new(
            "list_shapes",
            "Everything in the drawing from back to front, and what's selected.",
            |(): (), reply| Msg::Ask(Ask::List(reply)),
        )
        .reads(),
        Command::new("read_svg", "The whole drawing as SVG.", |(): (), reply| Msg::Ask(Ask::Source(reply))).reads(),
        Command::new(
            "duplicate_shapes",
            "Copies shapes, moved by a distance, and answers with the ids.",
            |wanted, reply| Msg::Ask(Ask::Duplicate(wanted, reply)),
        ),
        Command::new("group_shapes", "Makes a group of shapes and answers with its id.", |wanted, reply| {
            Msg::Ask(Ask::Group(wanted, reply))
        }),
        Command::new("ungroup", "Takes a group apart and answers with what was in it.", |wanted, reply| {
            Msg::Ask(Ask::Ungroup(wanted, reply))
        }),
        Command::new(
            "select_shapes",
            "Selects shapes for the person to see. No ids selects nothing.",
            |wanted, reply| Msg::Ask(Ask::Select(wanted, reply)),
        ),
        Command::new("undo", "Takes back the last change, whoever made it.", step(false))
            .only_if(editor.undo_label().is_some(), "there's nothing to take back"),
        Command::new("redo", "Does again what was last taken back.", step(true))
            .only_if(editor.redo_label().is_some(), "there's nothing to do again"),
    ];
    adders().into_iter().chain(changers()).chain(others).collect()
}

impl App {
    fn extra_look(&self, figure: &Figure, extras: &Extras) -> Outcome<Look> {
        let usual = self.new_look(matches!(figure, Figure::Line { .. }));
        let chosen =
            |words: &Option<String>, usual| words.as_deref().map(read_coat).transpose().map(|own| own.or(usual));
        let stroke = chosen(&extras.outline, usual.stroke)?;
        Ok(Look {
            fill: chosen(&extras.fill, usual.fill)?,
            stroke_width: extras.outline_width.or(usual.stroke_width).or(stroke.as_ref().map(|_| self.style.width)),
            stroke,
        })
    }

    fn add(&mut self, figure: &Figure, extras: Extras) -> Outcome<u64> {
        let look = self.extra_look(figure, &extras)?;
        let spot = spot(extras.parent_group, extras.layer);
        let details = Details { name: extras.name, description: extras.description };
        self.editor.perform("add", |drawing| add_shape(drawing, figure, &look, &details, spot)).map(|key| key.0)
    }

    fn change(&mut self, change: Change) -> Outcome<()> {
        let editor = &mut self.editor;
        match change {
            Change::Move(MoveShapes { ids, across, down }) => {
                editor.perform("move", |drawing| arrange::move_by(drawing, &keys(&ids), Vec2::new(across, down)))
            }
            Change::Fit(FitShapes { ids, bounds }) => {
                let to = Rect::from_origin_size((bounds.x, bounds.y), (bounds.width, bounds.height));
                editor.perform("resize", |drawing| arrange::fit(drawing, &keys(&ids), to))
            }
            Change::Rotate(RotateShapes { ids, degrees, about }) => {
                editor.perform("rotate", |drawing| arrange::rotate(drawing, &keys(&ids), degrees, about.map(point)))
            }
            Change::Align(AlignShapes { ids, edge }) => {
                let side = match edge {
                    Edge::Left => Side::Left,
                    Edge::Center => Side::Center,
                    Edge::Right => Side::Right,
                    Edge::Top => Side::Top,
                    Edge::Middle => Side::Middle,
                    Edge::Bottom => Side::Bottom,
                };
                editor.perform("align", |drawing| arrange::align(drawing, &keys(&ids), side))
            }
            Change::Reorder(ReorderShapes { ids, to }) => {
                let step = match to {
                    Shift::Front => Step::ToFront,
                    Shift::Forward => Step::Forward,
                    Shift::Backward => Step::Backward,
                    Shift::Back => Step::ToBack,
                };
                editor.perform("reorder", |drawing| arrange::reorder(drawing, &keys(&ids), step))
            }
            Change::MoveToGroup(MoveToGroup { ids, parent_group, layer }) => editor
                .perform("move to group", |drawing| arrange::move_to(drawing, &keys(&ids), spot(parent_group, layer))),
            Change::Paint(PaintShapes { ids, fill, outline, outline_width, opacity }) => {
                let keys = keys(&ids);
                let coats = [(Channel::Fill, fill), (Channel::Stroke, outline)];
                editor.perform("paint", |drawing| {
                    for (channel, words) in coats {
                        if let Some(words) = words {
                            coat(drawing, &keys, channel, &read_coat(&words)?)?;
                        }
                    }
                    if let Some(width) = outline_width {
                        set_stroke_width(drawing, &keys, width)?;
                    }
                    opacity.map_or(Ok(()), |opacity| set_opacity(drawing, &keys, opacity))
                })
            }
            Change::Describe(DescribeShape { id, name, description }) => editor.perform("describe", |drawing| {
                name.map_or(Ok(()), |name| rename(drawing, Key(id), &name))?;
                description.map_or(Ok(()), |description| describe(drawing, Key(id), &description))
            }),
            Change::Delete(Shapes { ids }) => editor.perform("delete", |drawing| arrange::delete(drawing, &keys(&ids))),
            Change::SetPage(SetPage { width, height }) => {
                editor.perform("page size", |drawing| arrange::set_page(drawing, width, height))
            }
        }
    }

    fn select_ids(&mut self, wanted: &[u64]) -> Outcome<Vec<u64>> {
        let wanted = keys(wanted);
        let scene = self.editor.drawing.scene();
        if let Some(missing) = wanted.iter().find(|key| scene.item(**key).is_none()) {
            return Err(Refusal::Missing(*missing));
        }
        self.scope = None;
        self.nodes.clear();
        self.editor.select(wanted);
        Ok(ids(self.editor.selection().iter().copied()))
    }

    pub(super) fn answer(&mut self, ask: Ask) {
        let looks = matches!(ask, Ask::List(_) | Ask::Source(_));
        if !looks && (self.gesture.is_some() || self.live.is_some() || self.pen.is_some()) {
            return ask.refuse("The person is in the middle of drawing something. Try again in a moment");
        }
        match ask {
            Ask::Add(figure, extras, reply) => reply.send(self.add(&figure, extras)),
            Ask::Change(change, reply) => reply.send(self.change(change)),
            Ask::Duplicate(MoveShapes { ids: from, across, down }, reply) => {
                let (keys, by) = (keys(&from), Vec2::new(across, down));
                let made = self.editor.perform("duplicate", |drawing| arrange::duplicate(drawing, &keys, by));
                reply.send(made.map(ids));
            }
            Ask::Group(GroupShapes { ids, name, description }, reply) => {
                let (keys, details) = (keys(&ids), Details { name, description });
                let made = self.editor.perform("group", |drawing| arrange::group(drawing, &keys, &details));
                reply.send(made.map(|key| key.0));
            }
            Ask::Ungroup(Ungroup { id }, reply) => {
                let freed = self.editor.perform("ungroup", |drawing| arrange::ungroup(drawing, Key(id)));
                reply.send(freed.map(ids));
            }
            Ask::Select(Shapes { ids }, reply) => reply.send(self.select_ids(&ids)),
            Ask::Step { forward, reply } => reply.send(self.step_back(forward).ok_or("There's nothing to do")),
            Ask::List(reply) => {
                let (entries, selected) = self.editor.outline();
                let shapes = entries.into_iter().map(listed).collect();
                let page = tell_bounds(self.editor.drawing.document().page());
                reply.done(Contents { page, selected: ids(selected), shapes });
            }
            Ask::Source(reply) => reply.done(self.editor.drawing.document().write()),
        }
    }
}
