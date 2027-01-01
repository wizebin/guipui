// Mirrors guipui::paint::raster.

@group(#{MATERIAL_BIND_GROUP}) @binding(1) var atlas: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var atlas_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var picture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var picture_sampler: sampler;

struct Vertex {
    // The last is how far away it is.
    @location(0) position: vec3<f32>,
    @location(1) local: vec2<f32>,
    @location(2) rect: vec4<f32>,
    @location(3) params: vec4<f32>,
    @location(4) fill: vec4<f32>,
    @location(5) border_top: vec4<f32>,
    @location(6) border_right: vec4<f32>,
    @location(7) border_bottom: vec4<f32>,
    @location(8) border_left: vec4<f32>,
    @location(9) uv: vec2<f32>,
    @location(10) clip: vec4<f32>,
    @location(11) radii: vec4<f32>,
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) rect: vec4<f32>,
    @location(2) params: vec4<f32>,
    @location(3) fill: vec4<f32>,
    @location(4) border_top: vec4<f32>,
    @location(5) border_right: vec4<f32>,
    @location(6) border_bottom: vec4<f32>,
    @location(7) border_left: vec4<f32>,
    @location(8) uv: vec2<f32>,
    @location(9) clip: vec4<f32>,
    @location(10) radii: vec4<f32>,
}

@vertex
fn vertex(vertex: Vertex) -> Varyings {
    var out: Varyings;
    out.position = vec4(vertex.position.xy, 0.0, vertex.position.z);
    out.local = vertex.local;
    out.rect = vertex.rect;
    out.params = vertex.params;
    out.fill = vertex.fill;
    out.border_top = vertex.border_top;
    out.border_right = vertex.border_right;
    out.border_bottom = vertex.border_bottom;
    out.border_left = vertex.border_left;
    out.uv = vertex.uv;
    out.clip = vertex.clip;
    out.radii = vertex.radii;
    return out;
}

fn rounded_rect_distance(point: vec2<f32>, rect: vec4<f32>, radii: vec4<f32>) -> f32 {
    let half = rect.zw * 0.5;
    let middle = rect.xy + half;
    var radius = radii.z;
    if point.x < middle.x {
        if point.y < middle.y { radius = radii.x; } else { radius = radii.w; }
    } else if point.y < middle.y {
        radius = radii.y;
    }
    let corner = clamp(radius, 0.0, min(half.x, half.y));
    let reach = abs(point - (rect.xy + half)) - half + corner;
    return length(max(reach, vec2(0.0))) + min(max(reach.x, reach.y), 0.0) - corner;
}

fn coverage(distance: f32) -> f32 {
    return clamp(0.5 - distance, 0.0, 1.0);
}

fn border_color(in: Varyings) -> vec4<f32> {
    let point = in.local;
    let top = point.y - in.rect.y;
    let right = in.rect.x + in.rect.z - point.x;
    let bottom = in.rect.y + in.rect.w - point.y;
    let left = point.x - in.rect.x;
    var nearest = top;
    var color = in.border_top;
    if right < nearest { nearest = right; color = in.border_right; }
    if bottom < nearest { nearest = bottom; color = in.border_bottom; }
    if left < nearest { color = in.border_left; }
    return color;
}

// How many pixels there are to each unit of distance from the shape's edge. Given, or 0 when it isn't even.
fn stretch_across(in: Varyings, across: vec2<f32>, down: vec2<f32>) -> f32 {
    if in.params.w > 0.0 { return in.params.w; }
    let here = rounded_rect_distance(in.local, in.rect, in.radii);
    let right = rounded_rect_distance(in.local + across, in.rect, in.radii);
    let below = rounded_rect_distance(in.local + down, in.rect, in.radii);
    return 1.0 / max(length(vec2(right - here, below - here)), 0.0001);
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
    let across = dpdx(in.local);
    let down = dpdy(in.local);
    let pixel = in.position.xy;
    if pixel.x < in.clip.x || pixel.y < in.clip.y || pixel.x >= in.clip.z || pixel.y >= in.clip.w {
        discard;
    }
    let mode = u32(in.params.z + 0.5);
    if mode == 4u {
        let stretch = stretch_across(in, across, down);
        let direction = vec2(cos(in.params.y), sin(in.params.y));
        let reach = (abs(direction.x) * in.rect.z + abs(direction.y) * in.rect.w) * 0.5;
        let from_middle = in.local - (in.rect.xy + in.rect.zw * 0.5);
        let along = clamp(dot(from_middle, direction) / (2.0 * max(reach, 0.000001)) + 0.5, 0.0, 1.0);
        let distance = rounded_rect_distance(in.local, in.rect, in.radii);
        return mix(in.fill, in.border_top, along) * coverage(distance * stretch);
    }
    if mode == 0u {
        let border_width = in.params.y;
        let stretch = stretch_across(in, across, down);
        let distance = rounded_rect_distance(in.local, in.rect, in.radii);
        let outer = coverage(distance * stretch);
        var inner = outer;
        if border_width > 0.0 {
            inner = coverage((distance + border_width) * stretch);
        }
        let border = border_color(in);
        return in.fill * inner + (border + in.fill * (1.0 - border.a)) * (outer - inner);
    }
    if mode == 6u {
        // A piece of a line, with how far along it and aside of it this is, and what it's cut to in the border's place.
        if any(in.rect.xy < in.border_top.xy) || any(in.rect.xy >= in.border_top.zw) {
            discard;
        }
        var stretch = in.params.w;
        if stretch <= 0.0 { stretch = 1.0 / max(length(vec2(across.y, down.y)), 0.0001); }
        let beyond = max(max(-in.local.x, in.local.x - in.params.x), 0.0);
        return in.fill * coverage((length(vec2(beyond, in.local.y)) - in.params.y) * stretch);
    }
    if mode == 3u {
        let stretch = stretch_across(in, across, down);
        let distance = rounded_rect_distance(in.local, in.rect, in.radii) * stretch;
        let through = clamp(0.5 - distance / (2.0 * max(in.params.y * stretch, 0.5)), 0.0, 1.0);
        return in.fill * (through * through * (3.0 - 2.0 * through));
    }
    if mode == 5u {
        // A layer, with where it is on what it's put on in the border's place.
        let at = (pixel - in.border_top.xy) / in.border_top.zw;
        var covered = 1.0;
        if in.params.y > 0.0 {
            covered = coverage(rounded_rect_distance(in.local, in.rect, in.radii) * stretch_across(in, across, down));
        }
        return textureSampleLevel(picture, picture_sampler, at, 0.0) * in.fill.a * covered;
    }
    var texel: vec4<f32>;
    if mode == 1u {
        texel = textureSampleLevel(atlas, atlas_sampler, in.uv, 0.0);
    } else {
        texel = textureSampleLevel(picture, picture_sampler, in.uv, 0.0);
    }
    var alpha = texel.a * in.fill.a;
    var color = texel.rgb * in.fill.rgb * alpha;
    if mode == 2u && in.params.y > 0.0 {
        // Its alpha is multiplied in already, and what has none adds its light.
        color = texel.rgb * in.fill.rgb * in.fill.a;
    }
    if any(in.radii > vec4(0.0)) {
        let covered = coverage(rounded_rect_distance(in.local, in.rect, in.radii) * stretch_across(in, across, down));
        alpha *= covered;
        color *= covered;
    }
    return vec4(color, alpha);
}
