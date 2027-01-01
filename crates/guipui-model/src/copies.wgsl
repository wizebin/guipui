@group(0) @binding(0) var larger: texture_2d<f32>;
@group(0) @binding(1) var between: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) spot: vec2<f32>,
}

@vertex
fn corner(@builtin(vertex_index) which: u32) -> Corner {
    let at = vec2(f32((which << 1u) & 2u), f32(which & 2u));
    return Corner(vec4(at * 2.0 - 1.0, 0.0, 1.0), vec2(at.x, 1.0 - at.y));
}

// In the middle of four, so it's what they are together.
@fragment
fn color(in: Corner) -> @location(0) vec4<f32> {
    return textureSample(larger, between, in.spot);
}
