use guipui::geometry::Point;
use guipui::paint::shader::{Effect, Overlay, Shader};

const FOIL: &str = "
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let color = shown(uv);
    let light = select(view.pointer, vec2(0.25, 0.2), view.pointer.x < 0.0);
    let along = uv.x * 1.6 + uv.y + (light.x - light.y) * 0.8;
    let rainbow = 0.5 + 0.5 * cos(6.2832 * (along + vec3(0.0, 0.33, 0.67)));
    let middle = (uv - light) * vec2(view.size.x / view.size.y, 1.0);
    let shine = 0.1 + 0.5 * exp(-dot(middle, middle) * 5.0);
    // Light can't be added to white, so pale colours are tinted instead.
    let pale = clamp(dot(color.rgb, vec3(0.33)), 0.0, 1.0);
    let tinted = color.rgb * mix(vec3(1.0), 0.35 + rainbow, shine * 1.3);
    let lit = color.rgb + rainbow * rainbow * shine * color.a;
    return vec4(mix(lit, tinted, pale), color.a);
}";

const WAVES: &str = "
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let height = view.values[0].x * view.scale;
    let across = uv.x * view.size.x / view.scale;
    let down = uv.y * view.size.y / view.scale;
    let by = vec2(sin(down * 0.09 + view.time * 2.1), sin(across * 0.05 + view.time * 3.0));
    return shown(uv + by * height / view.size);
}";

const DISSOLVE: &str = "
fn chance(at: vec2<f32>) -> f32 {
    return fract(sin(dot(at, vec2(12.9898, 78.233))) * 43758.547);
}

fn noise(at: vec2<f32>) -> f32 {
    let corner = floor(at);
    let part = smoothstep(vec2(0.0), vec2(1.0), fract(at));
    let top = mix(chance(corner), chance(corner + vec2(1.0, 0.0)), part.x);
    let bottom = mix(chance(corner + vec2(0.0, 1.0)), chance(corner + vec2(1.0, 1.0)), part.x);
    return mix(top, bottom, part.y);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let gone = view.values[0].x * 1.15;
    let at = uv * view.size / view.scale;
    let last = noise(at / 22.0) * 0.6 + noise(at / 7.0) * 0.3 + noise(at / 2.5) * 0.1;
    let left = last + 0.1 - gone;
    if gone <= 0.0 { return shown(uv); }
    let color = shown(uv) * step(0.0, left);
    let burning = (1.0 - smoothstep(0.0, 0.06, left)) * color.a;
    return vec4(mix(color.rgb, vec3(1.0, 0.32, 0.04) * color.a, burning), color.a);
}";

const TUBE: &str = "
fn curved(uv: vec2<f32>) -> vec2<f32> {
    let middle = uv * 2.0 - 1.0;
    return middle * (1.0 + middle.yx * middle.yx * view.values[0].x) * 0.5 + 0.5;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let at = curved(uv);
    let edge = (0.5 - abs(at - 0.5)) * view.size;
    let inside = clamp(min(edge.x, edge.y) + 0.5, 0.0, 1.0);
    let split = vec2(0.6 * view.scale / view.size.x, 0.0);
    var color = vec3(shown(at + split).r, shown(at).g, shown(at - split).b);
    let near = 1.6 * view.scale / view.size;
    let glow = shown(at + near).rgb + shown(at - near).rgb
        + shown(at + near * vec2(1.0, -1.0)).rgb + shown(at + near * vec2(-1.0, 1.0)).rgb;
    color = color * 1.05 + glow * 0.09;
    let line = 0.5 + 0.5 * cos(uv.y * view.size.y / view.scale * 6.2832 / 3.0);
    let band = smoothstep(0.94, 1.0, 1.0 - abs(fract(uv.y - view.time * 0.12) - 0.5) * 0.4);
    let middle = uv * 2.0 - 1.0;
    let corners = 1.0 - 0.35 * pow(dot(middle, middle) * 0.5, 2.0);
    return vec4(color * (1.0 - 0.28 * line) * (1.0 + 0.12 * band) * corners * inside, 1.0);
}";

const CURVE: f32 = 0.035;

pub fn foil() -> Effect {
    Effect::new(Shader::new(FOIL))
}

pub fn waves(height: f32) -> Effect {
    Effect::new(Shader::new(WAVES)).values(&[height]).reach(height).moving()
}

pub fn dissolve(gone: f32) -> Effect {
    Effect::new(Shader::new(DISSOLVE)).values(&[gone])
}

/// `TUBE` curves what's shown, so this does the same to presses.
fn curved(at: Point, values: &[f32; 8]) -> Point {
    let (across, down) = (at.x * 2.0 - 1.0, at.y * 2.0 - 1.0);
    let bent = |from: f32, other: f32| from * (1.0 + other * other * values[0]) * 0.5 + 0.5;
    Point::new(bent(across, down), bent(down, across))
}

pub fn tube() -> Overlay {
    let effect = Effect::new(Shader::new(TUBE)).values(&[CURVE]).moving();
    Overlay { effect, bend: Some(curved) }
}
