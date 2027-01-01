struct Lamp {
    // Where it is, then how far it reaches.
    place: vec4<f32>,
    color: vec4<f32>,
}

struct Scene {
    project: mat4x4<f32>,
    // To the two pictures of what the sun sees, the finer first.
    from_sun: array<mat4x4<f32>, 2>,
    // Where it is, or the way to it with a 0 last.
    eye: vec4<f32>,
    // How far something is from an eye that's only a way.
    away: vec4<f32>,
    // Towards it, then how high the ground is.
    sun: vec4<f32>,
    // Then whether shadows fall on everything.
    sunlight: vec4<f32>,
    above: vec4<f32>,
    below: vec4<f32>,
    fog: vec4<f32>,
    // Where fog starts, and one over how deep it is. How large a pixel is in each of the sun's pictures.
    depths: vec4<f32>,
    lamps: array<Lamp, 64>,
}

const UNCUT: f32 = 1e29;
const NO_LAMP: u32 = 255u;

// Has a picture, or is cut.
override rich: bool = false;
// Parts of it may not be there.
override holed: bool = false;
override clear: bool = false;
override adds: bool = false;
// How much nearer it's taken to be.
override nudge: f32 = 0.0;

@group(0) @binding(0) var<uniform> scene: Scene;
// Everyone's, three texels to each, and after a model's how far it is towards each of its shapes.
@group(0) @binding(1) var bones: texture_2d<f32>;

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var bumps: texture_2d<f32>;
@group(1) @binding(2) var picture_sampler: sampler;
@group(1) @binding(3) var shapes: texture_2d<f32>;

@group(2) @binding(0) var sun_map: texture_depth_2d;
@group(2) @binding(1) var sun_sampler: sampler_comparison;

struct Corner {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) across: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) glow: vec4<f32>,
    @location(5) finish: vec4<f32>,
    @location(6) spot: vec2<f32>,
    @location(7) bones: vec4<u32>,
    @location(8) weights: vec4<f32>,
    @location(9) shapes: u32,
    @location(10) tint: vec4<f32>,
    @location(11) wash: vec4<f32>,
    // Its first bone, whether fog hides it, how much it glows and how high it's cut.
    @location(12) more: vec4<u32>,
    @location(13) lamps: vec4<u32>,
}

struct Shown {
    @invariant @builtin(position) position: vec4<f32>,
    @location(0) place: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) glow: vec3<f32>,
    @location(4) across: vec4<f32>,
    // Taken within the triangle, or its edges would show what is beside it in its picture.
    @location(5) @interpolate(perspective, centroid) spot: vec2<f32>,
    @location(6) @interpolate(flat) lamps: vec4<u32>,
    // Its finish and its wash, packed.
    @location(7) @interpolate(flat) packed: vec2<u32>,
    // How high it's cut, and whether fog hides it.
    @location(8) @interpolate(flat) more: vec2<f32>,
}

// WGSL's own for this aren't in WebGL.
fn packed(four: vec4<f32>) -> u32 {
    let bytes = vec4<u32>(round(clamp(four, vec4(0.0), vec4(1.0)) * 255.0));
    return bytes.x | (bytes.y << 8u) | (bytes.z << 16u) | (bytes.w << 24u);
}

fn unpacked(bytes: u32) -> vec4<f32> {
    return vec4<f32>((vec4(bytes) >> vec4(0u, 8u, 16u, 24u)) & vec4(255u)) / 255.0;
}

fn texel(place: u32) -> vec4<f32> {
    let wide = textureDimensions(bones).x;
    return textureLoad(bones, vec2(place % wide, place / wide), 0);
}

fn shape(place: u32) -> vec4<f32> {
    let wide = textureDimensions(shapes).x;
    return textureLoad(shapes, vec2(place % wide, place / wide), 0);
}

fn bone(place: u32) -> mat3x4<f32> {
    return mat3x4(texel(place * 3u), texel(place * 3u + 1u), texel(place * 3u + 2u));
}

struct Shaped {
    position: vec3<f32>,
    normal: vec3<f32>,
}

fn shaped(corner: Corner) -> Shaped {
    var out = Shaped(corner.position, corner.normal.xyz);
    if corner.shapes > 0u {
        let head = shape(corner.shapes);
        let shares = (corner.more.x + u32(head.z)) * 3u;
        for (var at = 0u; at < u32(head.x); at++) {
            let place = u32(head.y) + at;
            let four = texel(shares + place / 4u);
            let share = four[place % 4u];
            out.position += shape(corner.shapes + 1u + at * 2u).xyz * share;
            out.normal += shape(corner.shapes + 2u + at * 2u).xyz * share;
        }
    }
    return out;
}

fn posed(corner: Corner) -> mat4x4<f32> {
    let held = corner.bones + corner.more.x;
    var rows = bone(held.x) * corner.weights.x;
    if corner.weights.x < 0.9999 {
        rows += bone(held.y) * corner.weights.y + bone(held.z) * corner.weights.z + bone(held.w) * corner.weights.w;
    }
    return transpose(mat4x4(rows[0], rows[1], rows[2], vec4(0.0, 0.0, 0.0, 1.0)));
}

fn way_to_eye(place: vec3<f32>) -> vec3<f32> {
    return normalize(scene.eye.xyz - place * scene.eye.w);
}

@vertex
fn model_corner(corner: Corner) -> Shown {
    let pose = posed(corner);
    let shape = shaped(corner);
    var place = pose * vec4(shape.position, 1.0);
    place += vec4(way_to_eye(place.xyz) * nudge, 0.0);
    let across = cross(pose[1].xyz, pose[2].xyz);
    let mirrored = select(1.0, -1.0, dot(across, pose[0].xyz) < 0.0);
    let normal = across * shape.normal.x + cross(pose[2].xyz, pose[0].xyz) * shape.normal.y
        + cross(pose[0].xyz, pose[1].xyz) * shape.normal.z;
    var out: Shown;
    out.position = scene.project * place;
    out.place = place.xyz;
    out.normal = normal * mirrored;
    out.color = corner.color * corner.tint;
    out.glow = corner.glow.rgb * corner.tint.rgb * bitcast<f32>(corner.more.z);
    out.across = vec4((pose * vec4(corner.across.xyz, 0.0)).xyz, corner.across.w * mirrored);
    out.spot = corner.spot;
    out.lamps = corner.lamps;
    // As its root, so that dark ones keep their shades in so few bits.
    let wash = vec4(sqrt(clamp(corner.wash.rgb, vec3(0.0), vec3(1.0))), corner.wash.a);
    out.packed = vec2(packed(corner.finish), packed(wash));
    out.more = vec2(bitcast<f32>(corner.more.w), f32(corner.more.y));
    return out;
}

struct Sunk {
    inside: bool,
    lit: f32,
    // How near the edge of the picture, from 0 to 1.
    edge: f32,
}

fn seen_by_sun(which: i32, place: vec3<f32>) -> Sunk {
    let at = scene.from_sun[which] * vec4(place, 1.0);
    let edge = max(abs(at.x), abs(at.y));
    let size = vec2<f32>(textureDimensions(sun_map));
    let step = 1.0 / size;
    if edge > 1.0 - 4.0 * step.y || at.z > 1.0 {
        return Sunk(false, 1.0, 1.0);
    }
    let spot = vec2((at.x * 0.5 + 0.5 + f32(which)) * 0.5, 0.5 - at.y * 0.5);
    var lit = 0.0;
    lit += textureSampleCompareLevel(sun_map, sun_sampler, spot + vec2(-0.75, -0.75) * step, at.z);
    lit += textureSampleCompareLevel(sun_map, sun_sampler, spot + vec2(0.75, -0.75) * step, at.z);
    lit += textureSampleCompareLevel(sun_map, sun_sampler, spot + vec2(-0.75, 0.75) * step, at.z);
    lit += textureSampleCompareLevel(sun_map, sun_sampler, spot + vec2(0.75, 0.75) * step, at.z);
    return Sunk(true, lit * 0.25, edge);
}

fn sunlit(place: vec3<f32>, normal: vec3<f32>) -> f32 {
    if scene.sunlight.w < 0.5 {
        return 1.0;
    }
    // Out from the surface by about a pixel, or it would be in its own shadow.
    let near = seen_by_sun(0, place + normal * scene.depths.z * 1.6);
    if near.inside {
        return near.lit;
    }
    let far = seen_by_sun(1, place + normal * scene.depths.w * 1.6);
    return mix(far.lit, 1.0, smoothstep(0.85, 1.0, far.edge));
}

fn from_lamps(which: vec4<u32>, place: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    var light = vec3(0.0);
    for (var at = 0u; at < 16u; at++) {
        let lamp = (which[at / 4u] >> (8u * (at % 4u))) & 255u;
        if lamp == NO_LAMP {
            break;
        }
        let way = scene.lamps[lamp].place.xyz - place;
        let square = dot(way, way);
        let part = square / (scene.lamps[lamp].place.w * scene.lamps[lamp].place.w);
        if part < 1.0 {
            let window = (1.0 - part * part) * (1.0 - part * part);
            let facing = max(dot(normal, way) / sqrt(max(square, 1e-6)), 0.0);
            light += scene.lamps[lamp].color.rgb * (window * facing / max(square, 0.01));
        }
    }
    return light;
}

fn in_fog(color: vec3<f32>, place: vec3<f32>, foggy: f32) -> vec3<f32> {
    let away = select(dot(scene.away, vec4(place, 1.0)), distance(place, scene.eye.xyz), scene.eye.w > 0.5);
    let part = clamp((away - scene.depths.x) * scene.depths.y, 0.0, 1.0) * foggy;
    if adds {
        return color * (1.0 - part);
    }
    return mix(color, scene.fog.rgb, part);
}

@fragment
fn model_color(in: Shown, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let finish = unpacked(in.packed.x);
    let wash = unpacked(in.packed.y);
    var base = in.color;
    var glow = in.glow;
    var normal = normalize(in.normal + vec3(0.0, 1e-9, 0.0));
    let toward = way_to_eye(in.place);
    var inside = false;
    if rich {
        var seen = textureSample(picture, picture_sampler, in.spot);
        if (u32(in.more.y) & 2u) != 0u {
            seen = vec4(seen.rgb / max(seen.a, 1e-3), seen.a);
        }
        let lean = textureSample(bumps, picture_sampler, in.spot).xyz * 2.0 - 1.0;
        if holed && (in.place.y > in.more.x || (!clear && seen.a < 0.5)) {
            discard;
        }
        base *= seen;
        glow *= seen.rgb;
        inside = in.more.x < UNCUT && dot(normal, toward) < 0.0;
        if finish.w > 0.5 && dot(in.across.xyz, in.across.xyz) > 0.0 {
            let right = normalize(in.across.xyz);
            normal = normalize(right * lean.x + cross(normal, right) * in.across.w * lean.y + normal * lean.z);
        }
    }
    if !front {
        normal = -normal;
    }
    base = vec4(mix(base.rgb, wash.rgb * wash.rgb, wash.a), base.a);
    glow *= 1.0 - wash.a;
    var color = base.rgb;
    if inside {
        // As dark by day as by night, next to what's around it.
        color *= 0.3 * min(scene.above.rgb + scene.sunlight.rgb, vec3(1.0));
    } else if finish.z > 0.5 {
        color += glow;
    } else {
        let sun = scene.sun.xyz;
        let metal = finish.x;
        let rough = clamp(finish.y, 0.08, 1.0);
        let facing = dot(normal, sun);
        var lit = mix(max(facing, 0.0), smoothstep(-0.25, 0.75, facing), scene.above.w);
        if lit > 0.0 {
            lit *= sunlit(in.place, normalize(in.normal + vec3(0.0, 1e-9, 0.0)) * select(-1.0, 1.0, front));
        }
        let sky = mix(scene.below.rgb, scene.above.rgb, normal.y * 0.5 + 0.5);
        let half_way = normalize(sun + toward);
        let sharp = 2.0 / pow(rough, 3.0);
        let shine = pow(max(dot(normal, half_way), 0.0), sharp) * (1.0 - rough) * lit;
        // What's as rough as can be, as earth is, has no sheen at its edges.
        let edge = pow(1.0 - max(dot(normal, toward), 0.0), 3.0) * (0.5 + 0.5 * normal.y) * min((1.0 - rough) * 10.0, 1.0);
        let sheen = mix(vec3(0.9), color * 1.6, metal);
        // Black is for outlines, which should stay so.
        let ink = min(max(color.r, max(color.g, color.b)) * 8.0, 1.0);
        let light = sky + scene.sunlight.rgb * lit + from_lamps(in.lamps, in.place, normal);
        color = color * light + (sheen * shine * scene.sunlight.rgb * 1.18 + sky * edge * 0.35) * ink + glow * 0.6;
    }
    color = in_fog(color, in.place, f32(u32(in.more.y) & 1u));
    if adds {
        return vec4(color * base.a, 0.0);
    }
    return vec4(color, select(1.0, base.a, clear));
}

struct Cast {
    @builtin(position) position: vec4<f32>,
    @location(0) spot: vec2<f32>,
    // How far under where it's cut.
    @location(1) under: f32,
}

@vertex
fn cast_corner(corner: Corner) -> Cast {
    let place = posed(corner) * vec4(shaped(corner).position, 1.0);
    return Cast(scene.project * place, corner.spot, bitcast<f32>(corner.more.w) - place.y);
}

@fragment
fn cast_color(in: Cast) {
    let solid = textureSample(picture, picture_sampler, in.spot).a;
    if solid < 0.5 || in.under < 0.0 {
        discard;
    }
}

@vertex
fn ground_corner(corner: Corner) -> @builtin(position) vec4<f32> {
    let place = (posed(corner) * vec4(shaped(corner).position, 1.0)).xyz;
    let fallen = place - scene.sun.xyz * ((place.y - scene.sun.w) / scene.sun.y);
    return scene.project * vec4(fallen.x, scene.sun.w, fallen.z, 1.0);
}

@fragment
fn ground_color() -> @location(0) vec4<f32> {
    return vec4(0.0, 0.0, 0.0, 0.32);
}

@fragment
fn outline_color(in: Shown) -> @location(0) vec4<f32> {
    let solid = textureSample(picture, picture_sampler, in.spot).a;
    if solid < 0.5 || in.place.y > in.more.x {
        discard;
    }
    let wash = unpacked(in.packed.y);
    let edge = 1.0 - abs(dot(normalize(in.normal + vec3(0.0, 1e-9, 0.0)), way_to_eye(in.place)));
    return vec4(wash.rgb * wash.rgb, wash.a * mix(0.2, 1.0, edge * edge));
}

@vertex
fn furthest_corner(@builtin(vertex_index) corner: u32) -> @builtin(position) vec4<f32> {
    let at = vec2(f32((corner << 1u) & 2u), f32(corner & 2u));
    return vec4(at * 2.0 - 1.0, 1.0, 1.0);
}
