struct Scene {
    project: mat4x4<f32>,
    eye: vec4<f32>,
    // Towards the light, then how high the ground is.
    light: vec4<f32>,
}

@group(0) @binding(0) var<uniform> scene: Scene;
@group(0) @binding(1) var<uniform> bones: array<mat4x4<f32>, 240>;

struct Corner {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) bones: vec4<u32>,
    @location(4) weights: vec4<f32>,
    @location(5) glow: vec3<f32>,
    @location(6) finish: vec2<f32>,
}

struct Shown {
    @builtin(position) position: vec4<f32>,
    @location(0) place: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) glow: vec3<f32>,
    @location(4) finish: vec2<f32>,
}

fn posed(corner: Corner) -> mat4x4<f32> {
    return bones[corner.bones.x] * corner.weights.x + bones[corner.bones.y] * corner.weights.y
        + bones[corner.bones.z] * corner.weights.z + bones[corner.bones.w] * corner.weights.w;
}

@vertex
fn model_corner(corner: Corner) -> Shown {
    let pose = posed(corner);
    let place = pose * vec4(corner.position, 1.0);
    let across = cross(pose[1].xyz, pose[2].xyz);
    let mirrored = select(1.0, -1.0, dot(across, pose[0].xyz) < 0.0);
    let normal = across * corner.normal.x + cross(pose[2].xyz, pose[0].xyz) * corner.normal.y
        + cross(pose[0].xyz, pose[1].xyz) * corner.normal.z;
    return Shown(scene.project * place, place.xyz, normal * mirrored, corner.color, corner.glow, corner.finish);
}

@fragment
fn model_color(in: Shown, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let normal = normalize(in.normal + vec3(0.0, 1e-9, 0.0)) * select(-1.0, 1.0, front);
    let toward = normalize(scene.eye.xyz - in.place);
    let light = scene.light.xyz;
    let metal = in.finish.x;
    let rough = clamp(in.finish.y, 0.08, 1.0);
    let lit = smoothstep(-0.25, 0.75, dot(normal, light));
    let sky = mix(vec3(0.16, 0.14, 0.17), vec3(0.42, 0.46, 0.55), normal.y * 0.5 + 0.5);
    let half_way = normalize(light + toward);
    let sharp = 2.0 / pow(rough, 3.0);
    let shine = pow(max(dot(normal, half_way), 0.0), sharp) * (1.0 - rough) * lit;
    let edge = pow(1.0 - max(dot(normal, toward), 0.0), 3.0) * (0.5 + 0.5 * normal.y);
    let sheen = mix(vec3(0.9), in.color.rgb * 1.6, metal);
    // Black is for outlines, which should stay so.
    let ink = min(max(in.color.r, max(in.color.g, in.color.b)) * 8.0, 1.0);
    let color = in.color.rgb * (sky + vec3(1.0, 0.96, 0.9) * lit * 0.85) 
        + (sheen * shine + sky * edge * 0.35) * ink + in.glow * 0.6;
    return vec4(color, in.color.a);
}

@vertex
fn shadow_corner(corner: Corner) -> @builtin(position) vec4<f32> {
    let place = (posed(corner) * vec4(corner.position, 1.0)).xyz;
    let fallen = place - scene.light.xyz * ((place.y - scene.light.w) / scene.light.y);
    return scene.project * vec4(fallen.x, scene.light.w, fallen.z, 1.0);
}

@fragment
fn shadow_color() -> @location(0) vec4<f32> {
    return vec4(0.0, 0.0, 0.0, 0.32);
}
