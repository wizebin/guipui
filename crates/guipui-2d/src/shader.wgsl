struct Camera {
    // From the scene to the screen's pixels, and from those to what the GPU wants.
    turn: vec4<f32>,
    moved: vec2<f32>,
    size: vec2<f32>,
    pixels: f32,
    up: f32,
    whole: f32,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var smoothly: sampler;

const PICTURE = 0u;
const BOX = 1u;
const LINE = 2u;
const ADDS = 4u;
const SMOOTH = 8u;
const UPRIGHT = 16u;

struct Corner {
    @location(0) place: vec2<f32>,
    @location(1) offset: vec2<f32>,
    @location(2) at: vec2<f32>,
    @location(3) shape: vec4<f32>,
    @location(4) color: vec4<f32>,
    @location(5) wash: vec4<f32>,
    @location(6) kind: u32,
}

struct Shown {
    @builtin(position) place: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) shape: vec4<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) wash: vec4<f32>,
    @location(4) @interpolate(flat) kind: u32,
}

fn as_light(color: vec3<f32>) -> vec3<f32> {
    let low = color / 12.92;
    let high = pow((color + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, color <= vec3<f32>(0.04045));
}

@vertex
fn vertex(corner: Corner) -> Shown {
    var place = corner.place;
    var at = corner.at;
    var shape = corner.shape;
    var color = vec4<f32>(as_light(corner.color.rgb), corner.color.a);
    let what = corner.kind & 3u;
    if what == PICTURE {
        // `offset` is how far down it is.
        place += corner.offset * camera.up;
    } else if what == BOX {
        // `offset` is which way it's turned. It's a pixel larger all round, for its edge.
        let side = abs(at);
        let least = max(side, vec2<f32>(0.5 / camera.pixels));
        color.a *= (side.x / least.x) * (side.y / least.y);
        at = sign(at) * (least + 1.0 / camera.pixels);
        shape = vec4<f32>(least, min(shape.z, min(least.x, least.y)), shape.w);
        place += corner.offset * at.x + vec2<f32>(-corner.offset.y, corner.offset.x) * at.y;
    } else if what == LINE {
        // `offset` is which way the edge goes, and `shape` is half its length, half its width and which way it goes.
        let thinnest = 0.5 / camera.pixels;
        if shape.y < thinnest {
            color.a *= shape.y / thinnest;
            at += corner.offset * (thinnest - shape.y);
            shape.y = thinnest;
        }
        at += corner.offset / camera.pixels;
        place += shape.zw * at.x + vec2<f32>(-shape.w, shape.z) * at.y;
    } else {
        place += corner.offset / camera.pixels;
    }
    var pixel = mat2x2<f32>(camera.turn.xy, camera.turn.zw) * place + camera.moved;
    if camera.whole > 0.0 && (corner.kind & UPRIGHT) != 0u {
        // A little more than half, so that two corners that are both halfway go the same way.
        pixel = floor(pixel + 0.51);
    }
    var shown: Shown;
    shown.place = vec4<f32>(pixel * vec2<f32>(2.0, -2.0) / camera.size + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    shown.at = at;
    shown.shape = shape;
    shown.color = color;
    shown.wash = vec4<f32>(as_light(corner.wash.rgb), corner.wash.a);
    shown.kind = corner.kind;
    return shown;
}

fn texel(shown: Shown, across: vec2<f32>) -> vec4<f32> {
    var at = shown.at;
    if (shown.kind & SMOOTH) == 0u {
        // Each of its pixels is one colour, but for the one of the screen's that an edge of it goes through.
        let edge = floor(at + 0.5);
        at = edge + clamp((at - edge) / max(across, vec2<f32>(1e-6)), vec2<f32>(-0.5), vec2<f32>(0.5));
    }
    // None of the next cell shows.
    at = clamp(at, shown.shape.xy + 0.5, shown.shape.zw - 0.5);
    return textureSampleLevel(picture, smoothly, at / vec2<f32>(textureDimensions(picture)), 0.0);
}

@fragment
fn fragment(shown: Shown) -> @location(0) vec4<f32> {
    let across = fwidth(shown.at);
    let what = shown.kind & 3u;
    var color = vec4<f32>(shown.color.rgb, 1.0) * shown.color.a;
    if what == PICTURE {
        let found = texel(shown, across);
        let tinted = found * vec4<f32>(shown.color.rgb, 1.0);
        let washed = mix(tinted.rgb, shown.wash.rgb * found.a, shown.wash.a);
        color = vec4<f32>(washed, found.a) * shown.color.a;
    } else if what == BOX {
        let outside = abs(shown.at) - shown.shape.xy + shown.shape.z;
        var far = length(max(outside, vec2<f32>(0.0))) + min(max(outside.x, outside.y), 0.0) - shown.shape.z;
        if shown.shape.w > 0.0 {
            far = abs(far + shown.shape.w * 0.5) - shown.shape.w * 0.5;
        }
        color *= clamp(0.5 - far * camera.pixels, 0.0, 1.0);
    } else if what == LINE {
        let nearest = vec2<f32>(clamp(shown.at.x, -shown.shape.x, shown.shape.x), 0.0);
        let far = distance(shown.at, nearest) - shown.shape.y;
        color *= clamp(0.5 - far * camera.pixels, 0.0, 1.0);
    } else {
        color *= shown.at.x;
    }
    return vec4<f32>(color.rgb, select(color.a, 0.0, (shown.kind & ADDS) != 0u));
}
