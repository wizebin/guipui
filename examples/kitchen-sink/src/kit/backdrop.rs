use std::f32::consts::TAU;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use guipui::element::{Element, MotionInput, column};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::shader::{Effect, Shader};
use guipui::style::Length;
use guipui::ui::layout::Place;
use guipui_widgets::theme::Theme;

const FLOWING: &str = "
fn color_in(packed: f32) -> vec3<f32> {
    let color = vec3(floor(packed / 65536.0), floor(packed / 256.0) % 256.0, packed % 256.0) / 255.0;
    return mix(color / 12.92, pow((color + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), color));
}

fn place_in(packed: f32, unit: f32) -> vec2<f32> {
    return vec2(packed % 4096.0, floor(packed / 4096.0)) / unit;
}

fn ripple(at: vec2<f32>, middle: vec2<f32>, age: f32) -> vec3<f32> {
    let away = at - middle;
    let far = max(length(away), 0.001);
    let behind = far - age * 0.75;
    let height = sin(behind * 26.0) * exp(-behind * behind * 60.0) * exp(-age * 2.2);
    return vec3(away / far * height * 0.12, height);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let size = view.size / view.scale;
    let unit = max(min(size.x, size.y), 1.0);
    let place = uv * size / unit;
    let pointer = place_in(view.values[0].w, unit);
    let one = ripple(place, place_in(view.values[1].x, unit), view.values[1].y);
    let two = ripple(place, place_in(view.values[1].z, unit), view.values[1].w);
    let away = place - pointer;
    let near = exp(-dot(away, away) * 7.0);
    let time = view.time * 0.35;
    var at = place + one.xy + two.xy - away * near * 0.45;
    at += 0.22 * vec2(sin(at.y * 2.7 + time * 1.3), cos(at.x * 2.3 - time));
    at += 0.11 * vec2(sin(at.y * 5.1 - time * 1.7), cos(at.x * 4.7 + time * 1.1));
    let first = smoothstep(0.1, 0.95, 0.5 + 0.5 * sin(at.x * 2.2 + at.y * 1.1 + time * 0.8));
    let second = smoothstep(0.25, 1.0, 0.5 + 0.5 * cos(at.y * 2.9 - at.x * 1.4 + time * 0.6));
    var color = mix(color_in(view.values[0].x), color_in(view.values[0].y), first);
    color = mix(color, color_in(view.values[0].z), second);
    color *= 1.0 + near * 0.3 + (one.z + two.z) * 0.6;
    // Wide, slow changes show as bands in 8 bits without this.
    let grain = fract(sin(dot(uv * view.size, vec2(12.9898, 78.233))) * 43758.547) - 0.5;
    return vec4(max(color + grain / 200.0 * (0.04 + color), vec3(0.0)), 1.0);
}";

const EASE: f32 = 5.0;
const LONGEST_FRAME: f32 = 0.1;
const LONG_AGO: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette(pub [Color; 3]);

impl Palette {
    pub const DUSK: Palette = Palette([Color::hex(0x1b_1448), Color::hex(0xb8_3280), Color::hex(0xf0_8a4b)]);
    pub const SEA: Palette = Palette([Color::hex(0x06_2743), Color::hex(0x0e_7490), Color::hex(0x5e_ead4)]);
    pub const MEADOW: Palette = Palette([Color::hex(0x14_3d2b), Color::hex(0x4d_9a4e), Color::hex(0xe9_d66b)]);

    pub fn quiet(theme: &Theme) -> Palette {
        let toward = |color: Color, part: f32| theme.background.mix(color, part);
        Palette([theme.background, toward(theme.accent, 0.3), toward(theme.danger, 0.22)])
    }
}

struct Flowing {
    pointer: Point,
    ripples: [(Point, f32); 2],
    waiting: Vec<Point>,
    taps: u32,
    pressed: Option<f32>,
    seen: Option<f32>,
}

/// What a backdrop remembers of the pointer, presses and typing. Keep one in `cx.state`. Clones share it.
#[derive(Clone)]
pub struct Flow {
    place: Place,
    flowing: Arc<Mutex<Flowing>>,
}

impl Default for Flow {
    fn default() -> Flow {
        let flowing = Flowing {
            pointer: Point::ZERO,
            ripples: [(Point::ZERO, -LONG_AGO); 2],
            waiting: Vec::new(),
            taps: 0,
            pressed: None,
            seen: None,
        };
        Flow { place: Place::default(), flowing: Arc::new(Mutex::new(flowing)) }
    }
}

impl PartialEq for Flow {
    fn eq(&self, other: &Flow) -> bool {
        Arc::ptr_eq(&self.flowing, &other.flowing)
    }
}

impl Flow {
    fn flowing(&self) -> MutexGuard<'_, Flowing> {
        self.flowing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A ripple for something with no place of its own, such as a key. Each starts somewhere new.
    pub fn tap(&self) {
        let mut flowing = self.flowing();
        flowing.taps += 1;
        let along = |step: f32| 0.12 + 0.76 * (flowing.taps as f32 * step).fract();
        let at = Point::new(along(0.618), along(0.755));
        flowing.waiting.push(at);
    }

    fn values(&self, input: &MotionInput, Palette(colors): Palette) -> [f32; 8] {
        let time = if input.less_motion { 0.0 } else { input.time };
        let size = self.place.get().size();
        let mut flowing = self.flowing();
        let fresh = flowing.seen.is_none();
        let passed = (time - flowing.seen.unwrap_or(time)).clamp(0.0, LONGEST_FRAME);
        flowing.seen = Some(time);
        let wander = Point::new(0.5 + 0.3 * (time * 0.4).sin(), 0.5 + 0.3 * (time * 0.31).cos());
        let toward = input.pointer.unwrap_or(Point::new(wander.x * size.width, wander.y * size.height));
        let part = if fresh { 1.0 } else { 1.0 - (-passed * EASE).exp() };
        let from = flowing.pointer;
        flowing.pointer = Point::new(from.x + (toward.x - from.x) * part, from.y + (toward.y - from.y) * part);
        let mut starts: Vec<Point> =
            flowing.waiting.drain(..).map(|at| Point::new(at.x * size.width, at.y * size.height)).collect();
        let press = input.pressed_at.filter(|(_, when)| flowing.pressed != Some(*when));
        if let Some((at, when)) = press {
            flowing.pressed = Some(when);
            starts.extend((!fresh).then_some(at));
        }
        for at in starts {
            let [one, two] = flowing.ripples;
            flowing.ripples = if one.1 <= two.1 { [(at, time), two] } else { [one, (at, time)] };
        }
        let [base, first, second] = colors.map(packed_color);
        let [one, two] = flowing.ripples.map(|(at, began)| (packed(at), (time - began).min(LONG_AGO)));
        [base, first, second, packed(flowing.pointer), one.0, one.1, two.0, two.1]
    }
}

/// Eight numbers are all an effect is given, so each holds as much as it can keep exactly.
fn packed_color(color: Color) -> f32 {
    let part = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round();
    part(color.red) * 65536.0 + part(color.green) * 256.0 + part(color.blue)
}

fn packed(at: Point) -> f32 {
    at.x.clamp(0.0, 4095.0).floor() + at.y.clamp(0.0, 4095.0).floor() * 4096.0
}

pub fn flowing(values: [f32; 8]) -> Effect {
    Effect::new(Shader::new(FLOWING)).values(&values).moving()
}

pub fn backdrop<M: Clone>(flow: &Flow, palette: Palette) -> Element<M> {
    let (place, flow) = (flow.place.clone(), flow.clone());
    let Palette([_, first, second]) = palette;
    column().size(Length::Fill(1.0), Length::Fill(1.0)).gradient(first, second, TAU / 8.0).place_in(&place).effect_by(
        move |input| {
            let effect = flowing(flow.values(input, palette));
            Effect { moves: !input.less_motion, ..effect }
        },
    )
}

#[cfg(test)]
mod tests {
    use guipui::element::MotionInput;
    use guipui::geometry::Point;

    use super::{Flow, LONG_AGO, Palette};

    #[test]
    fn presses_and_keys_start_ripples_and_the_oldest_goes_first() {
        let flow = Flow::default();
        let old = Some((Point::new(5.0, 5.0), 0.5));
        let at = |time: f32, pressed_at| {
            flow.values(&MotionInput { time, pressed_at, ..MotionInput::default() }, Palette::SEA)
        };
        assert_eq!(at(1.0, old)[5], LONG_AGO, "a press from before it showed says nothing");
        let pressed = at(1.1, Some((Point::new(20.0, 3.0), 1.1)));
        assert_eq!((pressed[4], pressed[5]), (20.0 + 3.0 * 4096.0, 0.0));
        flow.tap();
        let tapped = at(1.2, Some((Point::new(20.0, 3.0), 1.1)));
        assert!((tapped[5] - 0.1).abs() < 1e-3 && tapped[7] == 0.0);
        flow.tap();
        let again = at(1.3, None);
        assert!(again[5] == 0.0 && (again[7] - 0.1).abs() < 1e-3);
    }
}
