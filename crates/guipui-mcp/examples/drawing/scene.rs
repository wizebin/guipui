use std::collections::VecDeque;

use guipui::access::Role;
use guipui::command::{Command, Reply, Value};
use guipui::element::{Element, column, painted, row, text};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::canvas::{Painter, Path};
use guipui::ui::Ui;
use guipui_macros::Typed;
use guipui_mcp::Status;
use guipui_mcp::approval::Proposal;
use guipui_widgets::controls::{Tone, button, field};
use guipui_widgets::dialog::dialog;
use guipui_widgets::theme::Theme;

const THEME: Theme = Theme::DARK;
const SIZE: f32 = 60.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Typed)]
pub enum Layer {
    /// Drawn first, under the rest.
    Background,
    #[default]
    Main,
    Overlay,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct AddTriangle {
    /// The middle of it, from the top left of the drawing.
    pub position: Point,
    #[typed(default = Layer::Main)]
    pub layer: Layer,
    /// What it's a picture of, for people who can't see it.
    pub description: Option<String>,
    /// The id of the group to put it in, as list_shapes gives it.
    pub parent_group: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Typed)]
pub struct Shape {
    pub id: u32,
    pub name: String,
    pub is_group: bool,
    pub group: Option<u32>,
    pub layer: Layer,
    pub position: Point,
    pub angle: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Add(AddTriangle, Reply<u32>),
    List(Reply<Vec<Shape>>),
    Export(Reply<String>),
    Pick(u32),
    Turn(f32),
    Name(String),
    Undo,
    Clear,
    Clients(Status),
    Asked(Proposal),
    Answered(bool),
}

#[derive(Default)]
pub struct Scene {
    pub shapes: Vec<Shape>,
    pub picked: Option<u32>,
    pub quit: bool,
    pub exports: VecDeque<(Reply<String>, usize)>,
    past: Vec<Vec<Shape>>,
    clients: Vec<String>,
    asked: Option<Proposal>,
}

fn paint(painter: &mut Painter, (angle, lit): &(f32, bool)) {
    let middle = Point::new(SIZE / 2.0, SIZE / 2.0);
    let corner = |turn: f32| {
        let turned = (angle + turn - 90.0).to_radians();
        Point::new(middle.x + turned.cos() * SIZE * 0.45, middle.y + turned.sin() * SIZE * 0.45)
    };
    let mut path = Path::new();
    path.move_to(corner(0.0));
    path.line_to(corner(120.0));
    path.line_to(corner(240.0));
    path.close();
    painter.fill(&path, if *lit { THEME.accent } else { Color::hex(0x7a_88a8) });
}

fn triangle(shape: &Shape, picked: bool) -> Element<Msg> {
    let drawn = painted((shape.angle, picked), paint)
        .key(format!("shape-{}", shape.id))
        .size(SIZE, SIZE)
        .on_press(Msg::Pick(shape.id))
        .role(Role::Image)
        .label(shape.name.clone())
        .selected(picked)
        .value(shape.angle)
        .value_text(format!("turned {} degrees", shape.angle))
        .range(0, 359, 15)
        .on_set_value(Msg::Turn)
        .action("straighten", "Turns it back upright", Msg::Turn(0.0));
    if !picked {
        return drawn;
    }
    drawn.command(Command::simple("straighten", "Turns the picked shape back upright.", Msg::Turn(0.0)))
}

impl Scene {
    pub fn new() -> Scene {
        let group = |id: u32, name: &str| Shape {
            id,
            name: name.to_owned(),
            is_group: true,
            group: None,
            layer: Layer::Main,
            position: Point::ZERO,
            angle: 0.0,
        };
        Scene { shapes: vec![group(1, "Trees"), group(2, "Hills")], ..Scene::default() }
    }

    pub fn view(&self) -> Element<Msg> {
        let picked = self.shapes.iter().find(|shape| Some(shape.id) == self.picked);
        let mut drawn: Vec<&Shape> = self.shapes.iter().filter(|shape| !shape.is_group).collect();
        drawn.sort_by_key(|shape| shape.layer as u8);
        let triangles = drawn.into_iter().map(|shape| triangle(shape, Some(shape.id) == self.picked));
        let connected = match &self.clients[..] {
            [] => "No AI is connected".to_owned(),
            names => format!("Connected: {}", names.join(", ")),
        };
        let named = picked.map(|shape| {
            field(&THEME, shape.name.clone())
                .key("name")
                .label("Name")
                .on_change(|text: &str| Msg::Name(text.to_owned()))
        });
        let clear = button(&THEME, "Clear", Tone::Danger).key("clear").on_press(Msg::Clear).needs_confirmation();
        let tools = row()
            .gap(8)
            .child(button(&THEME, "Undo", Tone::Plain).key("undo").on_press(Msg::Undo).disabled(self.past.is_empty()))
            .child(clear)
            .child(named);
        let question = self.asked.as_ref().map(|asked| {
            let answers = row()
                .gap(8)
                .child(button(&THEME, "Don't allow", Tone::Plain).key("refuse").on_press(Msg::Answered(false)))
                .child(button(&THEME, "Allow", Tone::Danger).key("allow").on_press(Msg::Answered(true)));
            let words = text(format!("{} wants to {}", asked.client, asked.what)).color(THEME.text);
            dialog(&THEME, "Allow this?", vec![words, answers], Msg::Answered(false))
        });
        column()
            .size(640, 420)
            .pad(16)
            .gap(12)
            .background(THEME.background)
            .command(Command::new("add_triangle", "Adds a triangle and gives back its id.", Msg::Add))
            .command(Command::new("list_shapes", "Every shape and group.", |(): (), reply| Msg::List(reply)).reads())
            .command(Command::new("export", "Writes it all as text.", |(): (), reply| Msg::Export(reply)).reads())
            .command(
                Command::simple("undo", "Takes back the last change.", Msg::Undo)
                    .only_if(!self.past.is_empty(), "there's nothing to take back"),
            )
            .command(
                Command::simple("clear", "Removes every shape.", Msg::Clear)
                    .destroys()
                    .only_if(!self.shapes.is_empty(), "the drawing is empty already"),
            )
            .child(text(connected).key("connected").color(THEME.muted))
            .child(tools)
            .child(row().key("drawing").role(Role::Canvas).label("Drawing").gap(8).expand(1).children(triangles))
            .child(question)
    }

    fn change(&mut self) {
        self.past.push(self.shapes.clone());
    }

    fn add(&mut self, wanted: AddTriangle) -> Result<u32, String> {
        if let Some(group) = wanted.parent_group
            && !self.shapes.iter().any(|shape| shape.id == group && shape.is_group)
        {
            return Err(format!("parent_group: there's no group {group}"));
        }
        self.change();
        let id = self.shapes.iter().map(|shape| shape.id).max().unwrap_or(0) + 1;
        self.shapes.push(Shape {
            id,
            name: wanted.description.unwrap_or_else(|| format!("Triangle {id}")),
            is_group: false,
            group: wanted.parent_group,
            layer: wanted.layer,
            position: wanted.position,
            angle: 0.0,
        });
        Ok(id)
    }

    fn picked(&mut self) -> Option<&mut Shape> {
        self.shapes.iter_mut().find(|shape| Some(shape.id) == self.picked)
    }

    pub fn handle(&mut self, ui: &mut Ui<Msg>, message: Msg) {
        match message {
            Msg::Add(wanted, reply) => reply.send(self.add(wanted)),
            Msg::List(reply) => reply.done(self.shapes.clone()),
            Msg::Export(reply) => self.exports.push_back((reply, 0)),
            Msg::Pick(id) => self.picked = Some(id),
            Msg::Turn(angle) => {
                self.change();
                if let Some(shape) = self.picked() {
                    shape.angle = angle;
                }
            }
            Msg::Name(name) => {
                if let Some(shape) = self.picked() {
                    shape.name = name;
                }
            }
            Msg::Undo => self.shapes = self.past.pop().unwrap_or_default(),
            Msg::Clear => {
                self.change();
                self.shapes.clear();
            }
            Msg::Clients(status) => {
                self.clients = status.clients.into_iter().map(|client| client.name).collect();
                self.quit = status.finished;
            }
            Msg::Asked(proposal) => self.asked = Some(proposal),
            Msg::Answered(yes) => {
                if let Some(proposal) = self.asked.take().filter(|_| yes) {
                    proposal.allow();
                }
            }
        }
        ui.set_root(self.view());
    }

    pub fn work(&mut self) {
        let shapes = &self.shapes;
        self.exports.retain_mut(|(reply, done)| {
            if reply.cancelled() {
                return false;
            }
            if *done < shapes.len() {
                *done += 1;
                reply.progress(*done as f32 / shapes.len() as f32, format!("{done} of {}", shapes.len()));
                return true;
            }
            let names: Vec<Value> = shapes.iter().map(|shape| Value::Text(shape.name.clone())).collect();
            reply.done(format!("{} shapes: {names:?}", shapes.len()));
            false
        });
    }
}
