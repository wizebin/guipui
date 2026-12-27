struct GuipuiView {
    size: vec2<f32>,
    pointer: vec2<f32>,
    time: f32,
    scale: f32,
    opacity: f32,
    unused: f32,
    // Where in the texture a place is: its corner, then how much across and down.
    shown: vec4<f32>,
    clip: vec4<f32>,
    values: array<vec4<f32>, 2>,
}

@group(0) @binding(0) var<uniform> view: GuipuiView;
@group(0) @binding(1) var guipui_layer: texture_2d<f32>;
@group(0) @binding(2) var guipui_sampler: sampler;

struct GuipuiPlaced {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

fn shown(uv: vec2<f32>) -> vec4<f32> {
    let at = view.shown.xy + uv * view.shown.zw;
    let color = textureSampleLevel(guipui_layer, guipui_sampler, at, 0.0);
    let inside = step(vec2(0.0), at) * step(at, vec2(1.0));
    return color * inside.x * inside.y;
}

@vertex
fn guipui_place(@location(0) position: vec4<f32>, @location(1) uv: vec2<f32>) -> GuipuiPlaced {
    return GuipuiPlaced(position, uv);
}

@fragment
fn guipui_color(in: GuipuiPlaced) -> @location(0) vec4<f32> {
    let pixel = in.position.xy;
    if pixel.x < view.clip.x || pixel.y < view.clip.y || pixel.x >= view.clip.z || pixel.y >= view.clip.w {
        discard;
    }
    return effect(in.uv) * view.opacity;
}
