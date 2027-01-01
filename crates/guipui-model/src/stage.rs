//! Drawing models with a light and their shadows.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::mem::take;
use std::ops::Range;

use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use glam::{Mat4, Vec3, Vec4};
use guipui::paint::{Color, srgb_to_linear};

use crate::instance::{Instance, MOST_LAMPS, as_light, chosen, lamps_on};
use crate::light::{Lamp, Shadows, Sun};
use crate::model::{Blend, Look, Model, SHADOW_CELLS};
use crate::pipeline::{Kind, Maker, SUN_DEPTH, stencil_of};
use crate::pose::Pose;
use crate::quick::ByNumber;
use crate::scene::{Camera, Lens, Placed, Scene};
use crate::sent::{Kept, Sent};
use crate::sunlight::beams;
use crate::worn::Worn;

pub const SAMPLES: u32 = 4;
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
/// Texels across the picture of bones, and what one takes of them. A row holds whole ones.
const BONES_WIDE: u32 = 768;
const TEXELS: u32 = 3;
/// How many pixels across something is when a simpler model does as well, and when its shadow does.
const FAR_PIXELS: f32 = 60.0;
const SHADOW_PIXELS: f32 = 300.0;
/// How many pixels of the sun's a simpler model may be off by, or what casts it would be in its own shadow.
const SHADOW_SLACK: f32 = 2.0;
/// How many sizes it can be drawn at by turns with nothing made again, and for how many scenes one is kept.
const MOST_LAYERS: usize = 3;
const LAYERS_KEPT: u64 = 30;
const FIELD: f32 = 0.5;
const ROOM: f32 = 1.12;
const LIGHT: Vec3 = Vec3::new(-0.45, 1.0, 0.55);

/// Which of your own things `Stage::draw_among` has room for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Among {
    /// Over the background, with the models and their shadows still to come.
    Under,
    /// Over everything that isn't nearer, or over all of it if you don't ask how far that is.
    Over,
}

/// How a model is looked at. The light stays with the viewer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Round it, in radians. 0 sees its front.
    pub turn: f32,
    /// Up from level, in radians. Its shadow only shows from above.
    pub tilt: f32,
    pub zoom: f32,
    pub background: Color,
}

impl Default for View {
    fn default() -> View {
        View { turn: 0.5, tilt: 0.25, zoom: 1.0, background: Color::BLACK }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Seen {
    project: Mat4,
    from_sun: [Mat4; 2],
    eye: Vec4,
    away: Vec4,
    sun: Vec4,
    sunlight: Vec4,
    above: Vec4,
    below: Vec4,
    fog: Vec4,
    depths: Vec4,
    lamps: [[Vec4; 2]; MOST_LAMPS],
}

struct Layers {
    used: u64,
    size: (u32, u32),
    /// None when there's a sample to a pixel, which can go straight to the target.
    color: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
}

/// Everyone's bones, in a picture: a browser's graphics have nothing else that's big enough.
struct Bones {
    texture: wgpu::Texture,
    /// With what's seen by the camera, and by the sun in each of its two pictures.
    bound: [wgpu::BindGroup; 3],
}

impl Bones {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, seen: &[wgpu::Buffer; 3], tall: u32) -> Bones {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("guipui model bones"),
            size: wgpu::Extent3d { width: BONES_WIDE, height: tall, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bound = seen.each_ref().map(|seen| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("guipui model"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: seen.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                ],
            })
        });
        Bones { texture, bound }
    }
}

/// What the sun sees: its two pictures, side by side in one.
struct SunMap {
    pixels: u32,
    view: wgpu::TextureView,
    bound: wgpu::BindGroup,
}

impl SunMap {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, pixels: u32) -> SunMap {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("guipui model shadows"),
            size: wgpu::Extent3d { width: pixels * 2, height: pixels, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SUN_DEPTH,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("guipui model shadows"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        });
        SunMap { pixels, view, bound }
    }
}

/// Which corners of a model are drawn, and how.
type Drawn = Vec<(Kind, Range<u32>)>;

/// Triangles of one model, for instances next to each other.
struct Draw {
    kind: Kind,
    model: u64,
    instances: Range<u32>,
    indices: Range<u32>,
}

#[derive(Default)]
struct Ready {
    casts: [Vec<Draw>; 2],
    solid: Vec<Draw>,
    /// Those with outlines, which don't hide each other.
    hidden: Vec<Draw>,
    outlined: Vec<Draw>,
    ground: Vec<Draw>,
    clear: Vec<Draw>,
    nearest: Vec<Draw>,
    outlines: Vec<Draw>,
}

impl Ready {
    fn all(&self) -> impl Iterator<Item = &Draw> {
        let casts = self.casts.iter().flatten();
        let rest =
            [&self.solid, &self.hidden, &self.outlined, &self.ground, &self.clear, &self.nearest, &self.outlines];
        casts.chain(rest.into_iter().flatten())
    }
}

/// A model that's somewhere in what's being drawn.
struct Item<'scene> {
    placed: &'scene Placed<'scene>,
    middle: Vec3,
    /// The same for those that can be drawn at once.
    alike: u64,
    /// Its tint and its wash, as light.
    colors: [[f32; 4]; 2],
    first_bone: u32,
    here: bool,
    falls: [bool; 2],
    far: bool,
    /// Which of its shadows does, in each of the sun's pictures.
    casts: [usize; 2],
    lamps: [u8; 16],
    away: f32,
    /// How far away the first of those alike is.
    nearest: f32,
}

fn alike(placed: &Placed, far: bool, [near_cast, far_cast]: [usize; 2]) -> u64 {
    let ways = [placed.tint.alpha < 1.0, placed.cut.is_some(), far].map(u64::from);
    let number = ways.into_iter().fold(placed.model.id, |number, way| number << 1 | way);
    number << 4 | (near_cast as u64) << 2 | far_cast as u64
}

fn kind_of(look: Look, faded: bool, cut: bool, sent: &Sent) -> Kind {
    let both_sides = look.both_sides || cut;
    match look.blend {
        Blend::Adds => Kind::Adds { both_sides },
        Blend::Through => Kind::Through { both_sides },
        Blend::Solid if faded => Kind::Through { both_sides },
        Blend::Solid => Kind::Solid { both_sides, rich: sent.pictured || cut, holed: sent.holed || cut },
    }
}

/// Draws models with wgpu. What's sent of each is kept while it's in use, so keep the models and not copies read again.
pub struct Stage {
    device: wgpu::Device,
    queue: wgpu::Queue,
    maker: Maker,
    pipelines: HashMap<Kind, wgpu::RenderPipeline>,
    layout: wgpu::BindGroupLayout,
    map_layout: wgpu::BindGroupLayout,
    map_sampler: wgpu::Sampler,
    seen: [wgpu::Buffer; 3],
    bones: Bones,
    sun_map: SunMap,
    instances: wgpu::Buffer,
    kept: Kept,
    /// For the sizes it was last drawn at, the newest at the end.
    layers: Vec<Layers>,
    ready: Ready,
    /// Everyone's bones as they're sent, kept so as not to ask for the room again.
    rows: Vec<[Vec4; 3]>,
}

impl Stage {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Stage {
        Stage::with_samples(device, queue, format, SAMPLES)
    }

    /// With 1 sample to a pixel its edges are jagged, and it's less work for the GPU. 4 is the only other there always is.
    pub fn with_samples(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        samples: u32,
    ) -> Stage {
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let picture = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui model scene"),
            entries: &[
                entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT, uniform),
                entry(1, wgpu::ShaderStages::VERTEX, picture(wgpu::TextureSampleType::Float { filterable: false })),
            ],
        });
        let map_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui model shadows"),
            entries: &[
                entry(0, wgpu::ShaderStages::FRAGMENT, picture(wgpu::TextureSampleType::Depth)),
                entry(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                ),
            ],
        });
        let map_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("guipui model shadows"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let seen = [(); 3].map(|()| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("guipui model scene"),
                size: size_of::<Seen>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let kept = Kept::new(device, queue);
        let mut stage = Stage {
            device: device.clone(),
            queue: queue.clone(),
            maker: Maker::new(device, format, samples.max(1), [&layout, &kept.layout, &map_layout]),
            pipelines: HashMap::new(),
            bones: Bones::new(device, &layout, &seen, 1),
            sun_map: SunMap::new(device, &map_layout, &map_sampler, 1),
            layout,
            map_layout,
            map_sampler,
            seen,
            instances: instance_buffer(device, 64),
            kept,
            layers: Vec::new(),
            ready: Ready::default(),
            rows: Vec::new(),
        };
        let solid = |both_sides| Kind::Solid { both_sides, rich: false, holed: false };
        stage.make(&[solid(false), solid(true)]);
        stage
    }

    /// Makes everything any scene could need. The rest is otherwise made as it's first drawn, which takes a phone a few
    /// frames, so this is for while something is loading.
    pub fn make_ready(&mut self) {
        self.make(&Kind::all().collect::<Vec<_>>());
    }

    fn make(&mut self, kinds: &[Kind]) {
        let mut missing: Vec<Kind> = Vec::new();
        for kind in kinds {
            if !self.pipelines.contains_key(kind) && !missing.contains(kind) {
                missing.push(*kind);
            }
        }
        if !missing.is_empty() {
            let made = self.maker.make(&self.device, &missing);
            self.pipelines.extend(missing.into_iter().zip(made));
        }
    }

    pub fn samples(&self) -> u32 {
        self.maker.samples
    }

    /// One model by itself, as large as fits.
    pub fn draw(&mut self, target: &wgpu::TextureView, size: (u32, u32), model: &Model, pose: &Pose, view: &View) {
        let models = [Placed::new(model, pose)];
        self.draw_scene(target, size, &alone(model, view, &models, size.0 as f32 / size.1.max(1) as f32));
    }

    /// Every model of a scene, over its background.
    pub fn draw_scene(&mut self, target: &wgpu::TextureView, (width, height): (u32, u32), scene: &Scene) {
        self.draw_among(target, (width, height), scene, |_, _| {});
    }

    /// As `draw_scene`, with things of your own under the models and over them. `own` is called once for each, to draw into
    /// a pass that `paint` says more of.
    pub fn draw_among(
        &mut self,
        target: &wgpu::TextureView,
        (width, height): (u32, u32),
        scene: &Scene,
        mut own: impl FnMut(&mut wgpu::RenderPass, Among),
    ) {
        self.prepare((width, height), scene);
        let device = &self.device;
        let format = self.maker.format;
        let now = self.kept.scenes;
        self.layers.retain(|layers| now - layers.used < LAYERS_KEPT);
        if let Some(at) = self.layers.iter().position(|layers| layers.size == (width, height)) {
            let layers = self.layers.remove(at);
            self.layers.push(Layers { used: now, ..layers });
        } else {
            if self.layers.len() == MOST_LAYERS {
                self.layers.remove(0);
            }
            self.layers.push(Layers {
                size: (width, height),
                used: now,
                color: (self.samples() > 1).then(|| layer(device, format, self.samples(), width, height)),
                depth: layer(device, DEPTH, self.samples(), width, height),
            });
        }
        let Some(layers) = self.layers.last() else { return };
        let Color { red, green, blue, alpha } = scene.background;
        let [red, green, blue] = [red, green, blue].map(|channel| f64::from(srgb_to_linear(channel) * alpha));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("guipui model"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: layers.color.as_ref().unwrap_or(target),
                depth_slice: None,
                resolve_target: layers.color.is_some().then_some(target),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: red, g: green, b: blue, a: f64::from(alpha) }),
                    store: if layers.color.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &layers.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
            }),
            ..Default::default()
        });
        own(&mut pass, Among::Under);
        self.paint(&mut pass);
        own(&mut pass, Among::Over);
        drop(pass);
        self.queue.submit([encoder.finish()]);
    }

    /// Has covers that are `shown` be as they are now, until this is called again. `Scene::draw` does this.
    pub fn wear(&mut self, worn: Worn) {
        self.kept.worn = worn.0;
    }

    /// Sends what a scene needs, for `paint` to draw among things of your own.
    pub fn prepare(&mut self, (width, height): (u32, u32), scene: &Scene) {
        let limits = self.device.limits();
        self.kept.next_scene();
        let camera = &scene.camera;
        let aspect = width as f32 / height.max(1) as f32;
        let project = camera.matrix(aspect);
        let sun = scene.sun.toward.normalize_or(Vec3::Y);
        let ground = match scene.shadows {
            Shadows::Ground(height) if sun.y > 0.0 => Some(height),
            _ => None,
        };
        let pixels = match scene.shadows {
            Shadows::Everywhere(reach) => reach.pixels.clamp(64, limits.max_texture_dimension_2d / 2),
            _ => 1,
        };
        let mut beams = match scene.shadows {
            Shadows::Everywhere(reach) if scene.sun.strength > 0.0 && reach.far > 0.0 => {
                Some(beams(camera, aspect, &reach, sun, pixels))
            }
            _ => None,
        };
        let lamps = chosen(scene.lamps, camera.toward);

        let sides = sides(&project);
        let shown = |(middle, reach): (Vec3, f32)| sides.iter().all(|side| side.dot(middle.extend(1.0)) >= -reach);
        let most = (limits.max_texture_dimension_2d * BONES_WIDE / TEXELS) as usize;
        let mut rows = take(&mut self.rows);
        rows.clear();
        let mut items: Vec<Item> = Vec::with_capacity(scene.models.len());
        for placed in scene.models {
            let whole = placed.matrix();
            let ball = placed.ball(&whole);
            let here = shown(ball);
            let falls = match (&mut beams, ground) {
                _ if !placed.shadow => [false; 2],
                (Some(beams), _) => beams.each_mut().map(|beam| beam.takes(ball)),
                (None, Some(ground)) => {
                    let down = ((ball.0.y - ground) / sun.y).max(0.0);
                    [shown((ball.0 - sun * down, ball.1 / sun.y)), false]
                }
                (None, None) => [false; 2],
            };
            let model = placed.model;
            let shares = model.rest().shapes.len().div_ceil(TEXELS as usize * 4);
            let room = rows.len() + model.parts() + shares <= most;
            if !(here || falls[0] || falls[1]) || !room || model.pieces.is_empty() {
                continue;
            }
            self.kept.send(&self.device, &self.queue, model);
            let across = camera.pixels(ball.1, ball.0, height as f32);
            let far = across < FAR_PIXELS;
            // How many cells across it are as small as can be told apart.
            let enough = match &beams {
                Some(beams) => beams.each_ref().map(|beam| ball.1 * 2.0 / (beam.texel * SHADOW_SLACK)),
                None => [across / SHADOW_PIXELS * SHADOW_CELLS[0]; 2],
            };
            let casts =
                enough.map(|enough| SHADOW_CELLS.iter().rposition(|cells| enough <= *cells).map_or(0, |at| at + 1));
            items.push(Item {
                placed,
                middle: ball.0,
                alike: alike(placed, far, casts),
                colors: [as_light(placed.tint), as_light(placed.wash)],
                first_bone: rows.len() as u32,
                here,
                falls,
                far,
                casts,
                lamps: if here { lamps_on(&lamps, ball.0, placed.half_box(&whole, ball)) } else { [u8::MAX; 16] },
                away: (project * ball.0.extend(1.0)).w,
                nearest: f32::INFINITY,
            });
            rows.extend(model.bones(placed.pose).iter().map(|bone| {
                let across = (whole * *bone).transpose();
                [across.x_axis, across.y_axis, across.z_axis]
            }));
            rows.extend((0..shares).map(|row| {
                let share = |place: usize| placed.pose.shapes.get(row * 12 + place).copied().unwrap_or(0.0);
                [0, 4, 8].map(|four| Vec4::new(share(four), share(four + 1), share(four + 2), share(four + 3)))
            }));
        }
        self.send_bones(&mut rows);
        self.rows = rows;
        self.send_seen(
            scene,
            project,
            sun,
            ground,
            beams.as_ref().map(|beams| beams.map(|beam| (beam.matrix(), beam.texel))),
            &lamps,
        );

        let (ready, instances) = self.sorted(items, &project, beams.is_some());
        let mut kinds: Vec<Kind> = ready.all().map(|draw| draw.kind).collect();
        if !ready.hidden.is_empty() {
            kinds.push(Kind::Furthest);
        }
        self.make(&kinds);
        self.ready = ready;
        if self.instances.size() < size_of_val(&instances[..]) as u64 {
            self.instances = instance_buffer(&self.device, instances.len().next_power_of_two());
        }
        self.queue.write_buffer(&self.instances, 0, cast_slice(&instances));
        if beams.is_some() {
            if self.sun_map.pixels != pixels {
                self.sun_map = SunMap::new(&self.device, &self.map_layout, &self.map_sampler, pixels);
            }
            self.draw_sun_map();
        }
    }

    fn send_seen(
        &self,
        scene: &Scene,
        project: Mat4,
        sun: Vec3,
        ground: Option<f32>,
        beams: Option<[(Mat4, f32); 2]>,
        lamps: &[Lamp],
    ) {
        let camera = &scene.camera;
        let ahead = (camera.toward - camera.eye).normalize_or(Vec3::NEG_Y);
        let eye = match camera.lens {
            Lens::Deep(_) => camera.eye.extend(1.0),
            Lens::Flat(_) | Lens::Board(_) => (-ahead).extend(0.0),
        };
        let light = |color: Color, strength: f32| Vec4::from(as_light(color)).truncate() * strength;
        let fog = scene.fog.map_or([Vec4::ZERO; 2], |fog| {
            let deep = 1.0 / (fog.end - fog.start).max(1e-3);
            [light(fog.color, 1.0).extend(1.0), Vec4::new(fog.start, deep, 0.0, 0.0)]
        });
        let texels = beams.map_or([0.0; 2], |beams| beams.map(|(_, texel)| texel));
        let mut seen = Seen {
            project,
            from_sun: beams.map_or([Mat4::IDENTITY; 2], |beams| beams.map(|(matrix, _)| matrix)),
            eye,
            away: ahead.extend(-ahead.dot(camera.eye)),
            sun: sun.extend(ground.unwrap_or_default()),
            sunlight: light(scene.sun.color, scene.sun.strength).extend(f32::from(u8::from(beams.is_some()))),
            above: light(scene.sky.above, scene.sky.strength).extend(scene.sun.soft.clamp(0.0, 1.0)),
            below: light(scene.sky.below, scene.sky.strength).extend(0.0),
            fog: fog[0],
            depths: Vec4::new(fog[1].x, fog[1].y, texels[0], texels[1]),
            lamps: [[Vec4::ZERO; 2]; MOST_LAMPS],
        };
        for (slot, lamp) in seen.lamps.iter_mut().zip(lamps) {
            *slot = [lamp.place.extend(lamp.reach), light(lamp.color, lamp.strength).extend(0.0)];
        }
        self.queue.write_buffer(&self.seen[0], 0, bytes_of(&seen));
        for (buffer, (matrix, _)) in self.seen[1..].iter().zip(beams.into_iter().flatten()) {
            seen.project = matrix;
            self.queue.write_buffer(buffer, 0, bytes_of(&seen));
        }
    }

    /// In the order they're to be drawn.
    fn sorted(&self, mut items: Vec<Item>, project: &Mat4, casts: bool) -> (Ready, Vec<Instance>) {
        // The nearest first, as they hide the rest, but with those of a model together.
        let mut nearest: ByNumber<f32> = ByNumber::default();
        for item in &items {
            let near = nearest.entry(item.alike).or_insert(f32::INFINITY);
            *near = near.min(item.away);
        }
        for item in &mut items {
            item.nearest = nearest[&item.alike];
        }
        let mut items: Vec<&Item> = items.iter().collect();
        items.sort_by(|one, two| one.nearest.total_cmp(&two.nearest).then_with(|| one.alike.cmp(&two.alike)));
        let mut instances: Vec<Instance> = Vec::new();
        let mut ready = Ready::default();
        let solid = |item: &Item| {
            let pieces = &item.placed.model.pieces;
            item.here && item.placed.tint.alpha >= 1.0 && pieces.iter().any(|piece| piece.look.blend == Blend::Solid)
        };
        let outlined = |item: &Item| item.here && item.placed.outline.is_some();
        let pieces_of = |item: &Item, sent: &Sent, clear: bool| -> Drawn {
            let pieces = if item.far { &sent.far } else { &sent.pieces };
            let (faded, cut) = (item.placed.tint.alpha < 1.0, item.placed.cut.is_some());
            let kinds = pieces.iter().map(|piece| (kind_of(piece.look, faded, cut, sent), piece.indices.clone()));
            kinds.filter(|(kind, indices)| clear != matches!(kind, Kind::Solid { .. }) && !indices.is_empty()).collect()
        };
        let mut add = |draws: &mut Vec<Draw>,
                       items: &[&Item],
                       colors: fn(&Item) -> [[f32; 4]; 2],
                       what: &dyn Fn(&Item, &Sent) -> Drawn| {
            for alike in items.chunk_by(|one, two| one.alike == two.alike) {
                let model = alike[0].placed.model.id;
                let Some(sent) = self.kept.model(model) else { continue };
                let start = instances.len() as u32;
                instances.extend(
                    alike.iter().map(|item| Instance::new(item.placed, item.first_bone, colors(item), item.lamps)),
                );
                let all = start..instances.len() as u32;
                let whats = what(alike[0], sent).into_iter();
                draws.extend(whats.map(|(kind, indices)| Draw { kind, model, instances: all.clone(), indices }));
            }
        };
        let washed: fn(&Item) -> [[f32; 4]; 2] = |item| item.colors;
        let lined: fn(&Item) -> [[f32; 4]; 2] =
            |item| [item.colors[0], as_light(item.placed.outline.unwrap_or(Color::TRANSPARENT))];
        let picked = |wanted: &dyn Fn(&Item) -> bool| -> Vec<&Item> {
            items.iter().copied().filter(|item| wanted(item)).collect()
        };

        let plain = picked(&|item| solid(item) && !outlined(item));
        add(&mut ready.solid, &plain, washed, &|item, sent| pieces_of(item, sent, false));
        let marked = picked(&|item| solid(item) && outlined(item));
        add(&mut ready.outlined, &marked, washed, &|item, sent| pieces_of(item, sent, false));
        let marked = picked(&outlined);
        for (draws, kind) in [
            (&mut ready.hidden, Kind::Hidden),
            (&mut ready.nearest, Kind::Nearest),
            (&mut ready.outlines, Kind::Outline),
        ] {
            add(draws, &marked, lined, &|_, sent| vec![(kind, sent.body.clone())]);
        }
        if casts {
            for (which, draws) in ready.casts.iter_mut().enumerate() {
                let falling = picked(&|item| item.falls[which]);
                add(draws, &falling, washed, &|item, sent| {
                    let holed = sent.holed || item.placed.cut.is_some();
                    let kind = |both_sides| Kind::Cast { both_sides, holed };
                    sent.casts[item.casts[which]]
                        .iter()
                        .map(|cast| (kind(cast.both_sides), cast.indices.clone()))
                        .collect()
                });
            }
        } else {
            let falling = picked(&|item| item.falls[0]);
            add(&mut ready.ground, &falling, washed, &|item, sent| {
                sent.casts[item.casts[0]].iter().map(|cast| (Kind::Ground, cast.indices.clone())).collect()
            });
        }
        // Each shows what's behind it, which has to be there already.
        let clear = |item: &Item| {
            let pieces = &item.placed.model.pieces;
            item.here && (item.placed.tint.alpha < 1.0 || pieces.iter().any(|piece| piece.look.blend != Blend::Solid))
        };
        let mut clear = picked(&clear);
        let flat = |item: &Item| (*project * item.middle.extend(1.0)).z;
        clear.sort_by(|one, two| two.away.total_cmp(&one.away).then_with(|| flat(two).total_cmp(&flat(one))));
        add(&mut ready.clear, &clear, washed, &|item, sent| pieces_of(item, sent, true));
        (ready, instances)
    }

    fn draw_sun_map(&self) {
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("guipui model shadows"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.sun_map.view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let side = self.sun_map.pixels as f32;
        for (which, draws) in self.ready.casts.iter().enumerate() {
            pass.set_viewport(which as f32 * side, 0.0, side, side, 0.0, 1.0);
            pass.set_bind_group(0, &self.bones.bound[which + 1], &[]);
            self.draw_each(&mut pass, draws);
        }
        drop(pass);
        self.queue.submit([encoder.finish()]);
    }

    /// Draws what was prepared, into a pass with a target of the format this was made for, a depth of `DEPTH`, and as
    /// many `samples`. It uses the pass's stencil, which has to be 0.
    pub fn paint(&self, pass: &mut wgpu::RenderPass) {
        let ready = &self.ready;
        pass.set_bind_group(0, &self.bones.bound[0], &[]);
        for draws in [&ready.solid, &ready.hidden, &ready.outlined, &ready.ground, &ready.clear] {
            self.draw_each(pass, draws);
        }
        if let Some(furthest) = self.pipelines.get(&Kind::Furthest).filter(|_| !ready.hidden.is_empty()) {
            pass.set_pipeline(furthest);
            pass.set_stencil_reference(stencil_of(Kind::Furthest));
            pass.draw(0..3, 0..1);
            self.draw_each(pass, &ready.nearest);
            self.draw_each(pass, &ready.outlines);
        }
        pass.set_stencil_reference(0);
    }

    fn draw_each(&self, pass: &mut wgpu::RenderPass, draws: &[Draw]) {
        let (mut kind, mut model) = (None, None);
        for draw in draws {
            let (Some(sent), Some(pipeline)) = (self.kept.model(draw.model), self.pipelines.get(&draw.kind)) else {
                continue;
            };
            if kind != Some(draw.kind) {
                kind = Some(draw.kind);
                pass.set_pipeline(pipeline);
                pass.set_stencil_reference(stencil_of(draw.kind));
                if draw.kind.is_lit() {
                    pass.set_bind_group(2, &self.sun_map.bound, &[]);
                }
            }
            if model != Some(draw.model) {
                model = Some(draw.model);
                pass.set_bind_group(1, &sent.bound, &[]);
                pass.set_vertex_buffer(0, sent.vertices.slice(..));
                pass.set_index_buffer(sent.indices.slice(..), wgpu::IndexFormat::Uint32);
            }
            // A browser can't start from an instance other than the first, so the buffer does.
            let first = u64::from(draw.instances.start) * size_of::<Instance>() as u64;
            pass.set_vertex_buffer(1, self.instances.slice(first..));
            pass.draw_indexed(draw.indices.clone(), 0, 0..draw.instances.len() as u32);
        }
    }

    fn send_bones(&mut self, rows: &mut Vec<[Vec4; 3]>) {
        let tall = (rows.len() as u32 * TEXELS).div_ceil(BONES_WIDE);
        if tall == 0 {
            return;
        }
        if self.bones.texture.height() < tall {
            let most = self.device.limits().max_texture_dimension_2d;
            self.bones = Bones::new(&self.device, &self.layout, &self.seen, tall.next_power_of_two().min(most));
        }
        rows.resize((tall * BONES_WIDE / TEXELS) as usize, [Vec4::ZERO; 3]);
        self.queue.write_texture(
            self.bones.texture.as_image_copy(),
            cast_slice(rows),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(BONES_WIDE * size_of::<Vec4>() as u32),
                rows_per_image: None,
            },
            wgpu::Extent3d { width: BONES_WIDE, height: tall, depth_or_array_layers: 1 },
        );
    }
}

fn instance_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("guipui model instances"),
        size: (count * size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// What's in view is on the inner side of each of these.
pub(crate) fn sides(project: &Mat4) -> [Vec4; 5] {
    let rows = project.transpose();
    [
        rows.w_axis + rows.x_axis,
        rows.w_axis - rows.x_axis,
        rows.w_axis + rows.y_axis,
        rows.w_axis - rows.y_axis,
        rows.w_axis - rows.z_axis,
    ]
    .map(|side| side / side.truncate().length().max(f32::MIN_POSITIVE))
}

pub(crate) fn alone<'scene>(
    model: &Model,
    view: &View,
    models: &'scene [Placed<'scene>],
    aspect: f32,
) -> Scene<'scene> {
    let (low, high) = model.bounds();
    let (middle, radius) = ((low + high) * 0.5, ((high - low).length() * 0.5).max(1e-3) * ROOM);
    let narrow = (FIELD * 0.5).tan() * aspect.min(1.0);
    let away = radius / narrow.atan().sin() / view.zoom.max(0.05);
    let tilt = view.tilt.clamp(-FRAC_PI_2 + 0.01, FRAC_PI_2 - 0.01);
    let round = Mat4::from_rotation_y(view.turn);
    let from = round.transform_vector3(Vec3::new(0.0, tilt.sin(), tilt.cos()));
    let near = (away - radius * 3.0).max(away * 0.02);
    let far = away + radius * 6.0;
    let camera = Camera { near, far, ..Camera::new(middle + from * away, middle).lens(Lens::Deep(FIELD)) };
    Scene {
        sun: Sun { toward: round.transform_vector3(LIGHT), ..Sun::default() },
        shadows: if view.tilt > 0.0 { Shadows::Ground(low.y) } else { Shadows::None },
        background: view.background,
        ..Scene::new(camera, models)
    }
}

fn layer(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    samples: u32,
    width: u32,
    height: u32,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("guipui model layer"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
