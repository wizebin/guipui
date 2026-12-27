struct Blur {
    corner: vec2<i32>,
    step: i32,
    reach: i32,
    // How large what's read is.
    size: vec2<i32>,
    along: vec2<i32>,
    spread: f32,
    unused_a: f32,
    unused_b: f32,
    unused_c: f32,
}

@group(0) @binding(0) var<uniform> blur: Blur;
@group(0) @binding(1) var source: texture_2d<f32>;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn read(at: vec2<i32>) -> vec4<f32> {
    return textureLoad(source, clamp(at, vec2(0), blur.size - vec2(1)), 0);
}

@fragment
fn shrink(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let first = blur.corner + vec2<i32>(position.xy) * blur.step;
    var sum = vec4(0.0);
    for (var down = 0; down < blur.step; down++) {
        for (var across = 0; across < blur.step; across++) {
            sum += read(first + vec2(across, down));
        }
    }
    return sum / f32(blur.step * blur.step);
}

@fragment
fn spread(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let middle = vec2<i32>(position.xy);
    var sum = vec4(0.0);
    var weights = 0.0;
    for (var away = -blur.reach; away <= blur.reach; away++) {
        let part = f32(away) / blur.spread;
        let weight = exp(-0.5 * part * part);
        sum += read(middle + blur.along * away) * weight;
        weights += weight;
    }
    return sum / weights;
}
