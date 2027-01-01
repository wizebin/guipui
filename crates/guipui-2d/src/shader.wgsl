struct View {
    // From the scene to the screen's pixels, and from those to what the GPU wants.
    turn: vec4<f32>,
    moved: vec2<f32>,
    size: vec2<f32>,
    pixels: f32,
    up: f32,
    whole: f32,
    // How far a `Kept` is from where it was made.
    by: vec2<f32>,
    values: array<vec4<f32>, 2>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var guipui_picture: texture_2d<f32>;
@group(1) @binding(1) var guipui_smoothly: sampler;
@group(2) @binding(0) var guipui_beside: texture_2d<f32>;

const GUIPUI_PICTURE = 0u;
const GUIPUI_BOX = 1u;
const GUIPUI_LINE = 2u;
const GUIPUI_SOLID = 3u;
const GUIPUI_ADDS = 4u;
const GUIPUI_SMOOTH = 8u;
const GUIPUI_UPRIGHT = 16u;
const GUIPUI_SOFT = 32u;
const GUIPUI_EDGED = 64u;

struct GuipuiCorner {
    @location(0) place: vec2<f32>,
    @location(1) offset: vec2<f32>,
    @location(2) at: vec2<f32>,
    @location(3) shape: vec4<f32>,
    @location(4) color: vec4<f32>,
    @location(5) wash: vec4<f32>,
    @location(6) kind: u32,
}

struct GuipuiShown {
    @builtin(position) place: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) shape: vec4<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) wash: vec4<f32>,
    @location(4) @interpolate(flat) kind: u32,
    @location(5) scene: vec2<f32>,
}

fn guipui_as_light(color: vec3<f32>) -> vec3<f32> {
    let low = color / 12.92;
    let high = pow((color + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, color <= vec3<f32>(0.04045));
}

@vertex
fn guipui_vertex(corner: GuipuiCorner) -> GuipuiShown {
    var shown: GuipuiShown;
    var place = corner.place;
    var at = corner.at;
    var shape = corner.shape;
    var color = vec4<f32>(guipui_as_light(corner.color.rgb), corner.color.a);
    let what = corner.kind & 3u;
    if what == GUIPUI_PICTURE {
        // `offset` is how far down it is.
        place += corner.offset * view.up;
    } else if what == GUIPUI_BOX {
        // `offset` is which way it's turned. It's a pixel larger all round, for its edge.
        let side = abs(at);
        let least = max(side, vec2<f32>(0.5 / view.pixels));
        color.a *= (side.x / least.x) * (side.y / least.y);
        at = sign(at) * (least + 1.0 / view.pixels);
        shape = vec4<f32>(least, min(shape.z, min(least.x, least.y)), shape.w);
        place += corner.offset * at.x + vec2<f32>(-corner.offset.y, corner.offset.x) * at.y;
    } else if what == GUIPUI_LINE {
        // `offset` is which way the edge goes, and `shape` is half its length, half its width and which way it goes.
        let thinnest = 0.5 / view.pixels;
        if shape.y < thinnest {
            color.a *= shape.y / thinnest;
            at += corner.offset * (thinnest - shape.y);
            shape.y = thinnest;
        }
        at += corner.offset / view.pixels;
        place += shape.zw * at.x + vec2<f32>(-shape.w, shape.z) * at.y;
    } else {
        place += corner.offset / view.pixels;
    }
    shown.scene = place + view.by;
    var pixel = mat2x2<f32>(view.turn.xy, view.turn.zw) * (moved(shown.scene) - view.by) + view.moved;
    if view.whole > 0.0 && (corner.kind & GUIPUI_UPRIGHT) != 0u {
        // A little more than half, so that two corners that are both halfway go the same way.
        pixel = floor(pixel + 0.51);
    }
    shown.place = vec4<f32>(pixel * vec2<f32>(2.0, -2.0) / view.size + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    shown.at = at;
    shown.shape = shape;
    shown.color = color;
    shown.wash = vec4<f32>(guipui_as_light(corner.wash.rgb), corner.wash.a);
    shown.kind = corner.kind;
    return shown;
}

fn guipui_texel(shown: GuipuiShown, across: vec2<f32>) -> vec4<f32> {
    var at = shown.at;
    if (shown.kind & GUIPUI_SMOOTH) == 0u {
        // Each of its pixels is one colour, but for the one of the screen's that an edge of it goes through.
        let edge = floor(at + 0.5);
        at = edge + clamp((at - edge) / max(across, vec2<f32>(1e-6)), vec2<f32>(-0.5), vec2<f32>(0.5));
    }
    // None of the next cell shows.
    at = clamp(at, shown.shape.xy + 0.5, shown.shape.zw - 0.5);
    return textureSampleLevel(guipui_picture, guipui_smoothly, at / vec2<f32>(textureDimensions(guipui_picture)), 0.0);
}

// What `material` reads. It and `moved` come before all this.
struct Here {
    // In the scene.
    place: vec2<f32>,
    // From 0 to 1 across the sprite or the shape.
    within: vec2<f32>,
    // From 0 to 1 across the sheet.
    sheet: vec2<f32>,
}

var<private> guipui_seen: GuipuiShown;
// How much `at` changes from one pixel to the next, across and down.
var<private> guipui_slope: vec4<f32>;

fn guipui_here() -> Here {
    var within = vec2<f32>(0.5);
    var sheet = within;
    switch guipui_seen.kind & 3u {
        case GUIPUI_PICTURE: {
            within = (guipui_seen.at - guipui_seen.shape.xy) / (guipui_seen.shape.zw - guipui_seen.shape.xy);
            sheet = guipui_seen.at / vec2<f32>(textureDimensions(guipui_picture));
        }
        case GUIPUI_BOX: {
            within = guipui_seen.at * vec2<f32>(1.0, view.up) / guipui_seen.shape.xy * 0.5 + 0.5;
            sheet = within;
        }
        case GUIPUI_LINE: {
            within = guipui_seen.at / (guipui_seen.shape.xy + vec2<f32>(guipui_seen.shape.y, 0.0)) * 0.5 + 0.5;
            sheet = within;
        }
        default: {
            let middle = (guipui_seen.shape.xy + guipui_seen.shape.zw) * 0.5;
            let wide = max(guipui_seen.shape.zw - guipui_seen.shape.xy, vec2<f32>(1e-6));
            within = (guipui_seen.scene - view.by - middle) * vec2<f32>(1.0, view.up) / wide + 0.5;
            sheet = within;
        }
    }
    return Here(guipui_seen.scene, within, sheet);
}

// What's drawn this far from here in the scene, as light with alpha multiplied in.
fn drawn(away: vec2<f32>) -> vec4<f32> {
    var shown = guipui_seen;
    if (shown.kind & 3u) != GUIPUI_SOLID {
        let pixels = mat2x2<f32>(view.turn.xy, view.turn.zw) * away;
        shown.at += guipui_slope.xy * pixels.x + guipui_slope.zw * pixels.y;
        let outside = any(shown.at < shown.shape.xy) || any(shown.at > shown.shape.zw);
        if (shown.kind & 3u) == GUIPUI_PICTURE && outside && any(away != vec2<f32>(0.0)) {
            return vec4<f32>(0.0);
        }
    }
    return guipui_color_of(shown);
}

// The material's own picture, from 0 to 1 across it.
fn given(at: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(guipui_beside, guipui_smoothly, at, 0.0);
}

fn guipui_color_of(shown: GuipuiShown) -> vec4<f32> {
    let across = abs(guipui_slope.xy) + abs(guipui_slope.zw);
    let what = shown.kind & 3u;
    var color = vec4<f32>(shown.color.rgb, 1.0) * shown.color.a;
    if what == GUIPUI_PICTURE {
        let found = guipui_texel(shown, across);
        let tinted = found * vec4<f32>(shown.color.rgb, 1.0);
        let washed = mix(tinted.rgb, shown.wash.rgb * found.a, shown.wash.a);
        color = vec4<f32>(washed, found.a) * shown.color.a;
        if (shown.kind & GUIPUI_EDGED) != 0u {
            let inside = min(shown.at - shown.shape.xy, shown.shape.zw - shown.at);
            let each = max(vec2<f32>(length(guipui_slope.xz), length(guipui_slope.yw)), vec2<f32>(1e-6));
            let edge = clamp(inside / each, vec2<f32>(0.0), vec2<f32>(1.0));
            color *= edge.x * edge.y;
        }
    } else if what == GUIPUI_BOX {
        let outside = abs(shown.at) - shown.shape.xy + shown.shape.z;
        var far = length(max(outside, vec2<f32>(0.0))) + min(max(outside.x, outside.y), 0.0) - shown.shape.z;
        if shown.shape.w > 0.0 {
            far = abs(far + shown.shape.w * 0.5) - shown.shape.w * 0.5;
        }
        if (shown.kind & GUIPUI_SOFT) != 0u {
            let round = shown.shape.z >= min(shown.shape.x, shown.shape.y);
            if shown.shape.w > 0.0 || round {
                let deepest = select(min(shown.shape.x, shown.shape.y), shown.shape.w * 0.5, shown.shape.w > 0.0);
                color *= smoothstep(0.0, 1.0, -far / deepest);
            } else {
                // Each way by itself, or there would be a crease from each corner.
                let inside = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), 1.0 - abs(shown.at) / shown.shape.xy);
                color *= inside.x * inside.y;
            }
        } else {
            color *= clamp(0.5 - far * view.pixels, 0.0, 1.0);
        }
    } else if what == GUIPUI_LINE {
        let nearest = vec2<f32>(clamp(shown.at.x, -shown.shape.x, shown.shape.x), 0.0);
        let far = distance(shown.at, nearest) - shown.shape.y;
        color *= clamp(0.5 - far * view.pixels, 0.0, 1.0);
    } else {
        color *= shown.at.x;
    }
    return color;
}

@fragment
fn guipui_fragment(shown: GuipuiShown) -> @location(0) vec4<f32> {
    guipui_seen = shown;
    guipui_slope = vec4<f32>(dpdx(shown.at), dpdy(shown.at));
    let color = material(guipui_here());
    return vec4<f32>(color.rgb, select(color.a, 0.0, (shown.kind & GUIPUI_ADDS) != 0u));
}
