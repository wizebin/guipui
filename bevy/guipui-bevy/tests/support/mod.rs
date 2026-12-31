//! Checks each GPU frame against the CPU's. Frames come back late, so each must match one of the last few.

#![allow(dead_code, reason = "each test uses its own part")]

use std::path::Path;
use std::sync::{Arc, Mutex};

use bevy::app::{App, PluginsState};
use bevy::asset::{Assets, RenderAssetUsages};
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::color::Color as BevyColor;
use bevy::ecs::entity::Entity;
use bevy::ecs::observer::On;
use bevy::image::Image;
use bevy::math::UVec2;
use bevy::prelude::{DefaultPlugins, PluginGroup};
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::tasks::tick_global_task_pools_on_main_thread;
use bevy::window::{ExitCondition, WindowPlugin};
use bevy::winit::WinitPlugin;
use guipui::element::Element;
use guipui::event::Event;
use guipui::geometry::Size;
use guipui::paint::display::DrawCommand;
use guipui::paint::image::{Pixmap, Textures};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_bevy::faults::Faults;
use guipui_bevy::surface::{GuipuiFonts, GuipuiPlugin, GuipuiTextures, Surface, surface_camera};

pub const FRAME: f32 = 1.0 / 60.0;
const DRAIN: usize = 12;
const TOLERANCE: u8 = 3;

pub fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("../../../../crates/guipui/tests/fonts/ComicNeue-Bold.ttf").to_vec());
    fonts
}

pub enum Step {
    Event(Event),
    Frames(usize),
    Root(Box<Element<()>>),
}

#[derive(Debug)]
pub struct Mismatch {
    pub frame: usize,
    pub differing: usize,
}

pub struct Filmstrip {
    app: App,
    ui: Ui<()>,
    surface: Entity,
    scale: f32,
    physical: UVec2,
    fonts: Fonts,
    textures: Textures,
    received: Arc<Mutex<Vec<Vec<u8>>>>,
    frame: usize,
    submitted: Option<Vec<DrawCommand>>,
    references: Vec<Arc<Pixmap>>,
    captured: Vec<(usize, Pixmap)>,
}

impl Filmstrip {
    pub fn new(root: Element<()>, size: Size, scale: f32, textures: Textures) -> Filmstrip {
        let fonts = fonts();
        let physical = UVec2::new((size.width * scale).round() as u32, (size.height * scale).round() as u32);
        let mut app = App::new();
        let plugins = DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..Default::default() })
            .disable::<WinitPlugin>();
        app.add_plugins(plugins).add_plugins(GuipuiPlugin).insert_resource(GuipuiFonts(fonts.clone()));
        while app.plugins_state() == PluginsState::Adding {
            tick_global_task_pools_on_main_thread();
        }
        app.finish();
        app.cleanup();
        let mut target = Image::new(
            Extent3d { width: physical.x, height: physical.y, depth_or_array_layers: 1 },
            TextureDimension::D2,
            vec![0; (physical.x * physical.y * 4) as usize],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        target.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_DST
            | TextureUsages::COPY_SRC
            | TextureUsages::RENDER_ATTACHMENT;
        let target = app.world_mut().resource_mut::<Assets<Image>>().add(target);
        for (id, picture) in &textures {
            let image = Image::new(
                Extent3d { width: picture.width, height: picture.height, depth_or_array_layers: 1 },
                TextureDimension::D2,
                picture.data.clone(),
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            );
            let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
            app.world_mut().resource_mut::<GuipuiTextures>().0.insert(*id, handle);
        }
        let received: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
        let sink = received.clone();
        let world = app.world_mut();
        let camera =
            surface_camera(RenderTarget::Image(target.clone().into()), 0, 3, ClearColorConfig::Custom(BevyColor::NONE));
        world.spawn(camera);
        let surface = Surface { commands: Vec::new(), scale, physical, layer: 3, order: 0 };
        let surface = world.spawn(surface).id();
        world.spawn(Readback::texture(target)).observe(move |event: On<ReadbackComplete>| {
            sink.lock().unwrap().push(event.data.clone());
        });
        let ui = Ui::new(size, root).with_measure(fonts.clone());
        let mut film = Filmstrip {
            app,
            ui,
            surface,
            scale,
            physical,
            fonts,
            textures,
            received,
            frame: 0,
            submitted: None,
            references: Vec::new(),
            captured: Vec::new(),
        };
        film.settle();
        film
    }

    pub fn ui(&mut self) -> &mut Ui<()> {
        &mut self.ui
    }

    pub fn faults(&mut self) -> bevy::ecs::world::Mut<'_, Faults> {
        self.app.world_mut().resource_mut::<Faults>()
    }

    fn settle(&mut self) {
        for _ in 0..600 {
            self.advance();
            let current = self.references.last().expect("a frame was drawn");
            let ready =
                self.captured.last().is_some_and(|(_, frame)| frame.difference(current, TOLERANCE).differing == 0);
            if ready {
                self.captured.clear();
                return;
            }
        }
        panic!("the GPU never drew what was asked for");
    }

    fn advance(&mut self) {
        self.ui.tick(FRAME);
        let commands = self.ui.display_list();
        let reference = match (&self.submitted, self.references.last()) {
            (Some(previous), Some(last)) if *previous == commands => last.clone(),
            _ => Arc::new(guipui::paint::raster::rasterize(
                &commands,
                self.ui.size(),
                self.scale,
                &self.fonts,
                &self.textures,
            )),
        };
        if self.submitted.as_ref() != Some(&commands) {
            let world = self.app.world_mut();
            world.get_mut::<Surface>(self.surface).expect("the surface is there").commands = commands.clone();
            self.submitted = Some(commands);
        }
        self.references.push(reference);
        self.app.update();
        let arrived: Vec<Vec<u8>> = std::mem::take(&mut *self.received.lock().unwrap());
        for data in arrived {
            let frame = unpad(&data, self.physical.x, self.physical.y);
            self.captured.push((self.frame, frame));
        }
        self.frame += 1;
    }

    pub fn run(&mut self, steps: impl IntoIterator<Item = Step>) -> &mut Filmstrip {
        for step in steps {
            match step {
                Step::Event(event) => {
                    self.ui.handle(event);
                }
                Step::Frames(count) => (0..count).for_each(|_| self.advance()),
                Step::Root(root) => self.ui.set_root(*root),
            }
            self.advance();
        }
        (0..DRAIN).for_each(|_| self.advance());
        self
    }

    fn judged(&self) -> Vec<(usize, &Pixmap, usize, usize)> {
        let mut floor = 0;
        let mut judged = Vec::new();
        for (arrived, frame) in &self.captured {
            let candidates =
                (floor..=*arrived).map(|index| (index, frame.difference(&self.references[index], TOLERANCE).differing));
            let matched = candidates.clone().filter(|(_, differing)| *differing == 0).last();
            match matched {
                Some((index, _)) => {
                    floor = index;
                    judged.push((*arrived, frame, index, 0));
                }
                None => {
                    let (closest, differing) = candidates.min_by_key(|(_, differing)| *differing).unwrap_or((floor, 0));
                    judged.push((*arrived, frame, closest, differing));
                }
            }
        }
        judged
    }

    pub fn mismatches(&self) -> Vec<Mismatch> {
        self.judged()
            .into_iter()
            .filter(|(.., differing)| *differing > 0)
            .map(|(frame, _, _, differing)| Mismatch { frame, differing })
            .collect()
    }

    pub fn save_mismatches(&self, folder: &Path) {
        std::fs::create_dir_all(folder).expect("the folder can be made");
        for (arrived, frame, closest, differing) in self.judged() {
            if differing > 0 {
                frame.save_png(folder.join(format!("frame_{arrived:04}_gpu.png"))).expect("saves");
                let path = folder.join(format!("frame_{arrived:04}_asked_{closest:04}.png"));
                self.references[closest].save_png(path).expect("saves");
            }
        }
    }

    pub fn assert_every_frame_matches(&self) {
        let mismatches = self.mismatches();
        assert!(
            mismatches.is_empty(),
            "{} of {} frames showed what was never asked for: {mismatches:?}",
            mismatches.len(),
            self.captured.len()
        );
    }

    pub fn frames(&self) -> usize {
        self.captured.len()
    }

    pub fn changes(&self) -> Vec<(usize, &Pixmap)> {
        let mut changes: Vec<(usize, &Pixmap)> = Vec::new();
        for (arrived, frame) in &self.captured {
            if changes.last().is_none_or(|(_, previous)| previous.difference(frame, 0).differing > 0) {
                changes.push((*arrived, frame));
            }
        }
        changes
    }

    pub fn save_changes(&self, folder: &Path) {
        std::fs::create_dir_all(folder).expect("the folder can be made");
        for (arrived, frame) in self.changes() {
            frame.save_png(folder.join(format!("frame_{arrived:04}.png"))).expect("the frame saves");
        }
    }
}

fn unpad(data: &[u8], width: u32, height: u32) -> Pixmap {
    let row = (width * 4) as usize;
    let stride = row.div_ceil(256) * 256;
    let mut pixmap = Pixmap::new(width, height);
    for line in 0..height as usize {
        pixmap.data[line * row..(line + 1) * row].copy_from_slice(&data[line * stride..line * stride + row]);
    }
    pixmap
}
