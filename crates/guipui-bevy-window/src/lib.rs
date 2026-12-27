//! A window on Bevy with a guipui interface in it.

use bevy::a11y::{AccessibilityRequested, ActionRequest, ManageAccessibilityUpdates};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::{
    CursorOptions, MonitorSelection, PresentMode, PrimaryWindow, RequestRedraw, WindowMode, WindowRef, WindowResolution,
};
use bevy::winit::accessibility::ACCESS_KIT_ADAPTERS;
use bevy::winit::{EventLoopProxy, EventLoopProxyWrapper, UpdateMode, WinitSettings, WinitUserEvent};
use guipui::element::Element;
use guipui::paint::display::{Hints, Scrollbars};
use std::sync::{Arc, OnceLock};

use guipui::event::{Direction, Event, Key, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::paint::Color as Ink;
use guipui::platform::Cursor;
use guipui::ui::{Options, Ui};
use guipui_accesskit::bevy::bridge::Bridge;
use guipui_bevy::input::{PointerInput, cursor_icon};
use guipui_bevy::surface::{DrawSurfaces, GuipuiFonts, GuipuiPlugin, Surface, surface_camera};
#[cfg(not(target_arch = "wasm32"))]
use guipui_host::clipboard::SystemClipboard;
use guipui_host::{Held, STICK_SCROLL, STICK_SLACK, default_families, leaning, steer};

const UI_LAYER: usize = 1;

pub struct Window {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub assets: Option<String>,
    pub fonts: Vec<Vec<u8>>,
    pub system_fonts: bool,
    pub families: Vec<String>,
    pub scrollbars: bool,
    pub options: Options,
    pub hints: Option<Hints>,
    /// Shows how things are laid out on F12.
    pub inspector: bool,
    pub background: Ink,
    pub unpaced: bool,
    pub scale: Option<f32>,
    pub fullscreen: bool,
    pub accessible: bool,
}

impl Default for Window {
    fn default() -> Window {
        Window {
            title: "guipui".to_owned(),
            width: 1280,
            height: 800,
            assets: None,
            fonts: Vec::new(),
            system_fonts: true,
            families: default_families(),
            scrollbars: true,
            options: Options { tab_moves_focus: true, ..Options::default() },
            hints: Some(Hints::default()),
            inspector: cfg!(debug_assertions),
            background: Ink::BLACK,
            unpaced: false,
            scale: std::env::var("GUIPUI_SCALE").ok().and_then(|scale| scale.parse().ok()),
            fullscreen: std::env::var_os("GUIPUI_FULLSCREEN").is_some(),
            accessible: true,
        }
    }
}

/// Given the seconds since opening and since the last frame. Returns true to quit.
pub type EachFrame<M> = Box<dyn FnMut(&mut Ui<M>, f32, f32) -> bool + Send + Sync>;
type OnMessage<M> = Box<dyn FnMut(&mut Ui<M>, M) + Send + Sync>;

pub type Between<M> = Box<dyn FnMut(&mut Ui<M>) + Send + Sync>;

pub type Incoming<M> = Box<dyn FnMut(&mut Ui<M>) -> Vec<M> + Send + Sync>;

pub type Setup = Box<dyn FnOnce(&mut App)>;

#[derive(Clone)]
pub struct Waker(Arc<dyn Fn() + Send + Sync>);

impl Waker {
    pub fn wake(&self) {
        (self.0)();
    }
}

pub struct Hooks<M> {
    pub each_frame: Option<EachFrame<M>>,
    pub idle: Option<Between<M>>,
    /// Called when `idle` is. The messages it returns are handled as though the interface had raised them.
    pub incoming: Option<Incoming<M>>,
    pub closing: Option<Between<M>>,
    pub setup: Option<Setup>,
}

impl<M> Default for Hooks<M> {
    fn default() -> Hooks<M> {
        Hooks { each_frame: None, idle: None, incoming: None, closing: None, setup: None }
    }
}

#[derive(Resource)]
struct Interface<M: Clone + Send + Sync + 'static> {
    ui: Ui<M>,
    cursorless: bool,
    on_message: OnMessage<M>,
    each_frame: Option<EachFrame<M>>,
    idle: Option<Between<M>>,
    incoming: Option<Incoming<M>>,
    closing: Option<Between<M>>,
    access: Option<Bridge>,
    inspector: bool,
}

impl<M: Clone + Send + Sync + 'static> Interface<M> {
    fn handle(&mut self, event: Event) -> bool {
        let response = self.ui.handle(event);
        self.deliver(response.messages);
        response.consumed
    }

    fn incoming_messages(&mut self) -> Vec<M> {
        self.incoming.as_mut().map(|incoming| incoming(&mut self.ui)).unwrap_or_default()
    }

    fn deliver(&mut self, messages: Vec<M>) {
        for message in messages {
            (self.on_message)(&mut self.ui, message);
        }
    }
}

#[derive(Resource)]
struct Opening<M: Clone + Send + Sync + 'static>(Option<(Element<M>, Window)>);

pub fn run<M: Clone + Send + Sync + 'static>(
    window: Window,
    root: Element<M>,
    on_message: impl FnMut(&mut Ui<M>, M) + Send + Sync + 'static,
) {
    run_each_frame(window, root, on_message, None);
}

pub fn run_each_frame<M: Clone + Send + Sync + 'static>(
    window: Window,
    root: Element<M>,
    on_message: impl FnMut(&mut Ui<M>, M) + Send + Sync + 'static,
    each_frame: Option<EachFrame<M>>,
) {
    run_hooked(window, root, on_message, |_| Hooks { each_frame, ..Hooks::default() });
}

pub fn run_hooked<M: Clone + Send + Sync + 'static>(
    window: Window,
    root: Element<M>,
    on_message: impl FnMut(&mut Ui<M>, M) + Send + Sync + 'static,
    hooks: impl FnOnce(Waker) -> Hooks<M>,
) {
    // The event loop only exists once the app has its plugins, after the hooks are made.
    let proxy: Arc<OnceLock<EventLoopProxy<WinitUserEvent>>> = Arc::default();
    let woken = proxy.clone();
    let waker = Waker(Arc::new(move || {
        if let Some(proxy) = woken.get() {
            proxy.send_event(WinitUserEvent::WakeUp).ok();
        }
    }));
    let Hooks { each_frame, idle, incoming, closing, setup } = hooks(waker);
    let driven = each_frame.is_some();
    let primary = bevy::window::Window {
        title: window.title.clone(),
        resolution: match window.scale {
            Some(scale) => WindowResolution::new(window.width, window.height).with_scale_factor_override(scale),
            None => WindowResolution::new(window.width, window.height),
        },
        present_mode: if window.unpaced { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync },
        mode: match window.fullscreen {
            true => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            false => WindowMode::Windowed,
        },
        focused: !driven,
        ..default()
    };
    let assets = window.assets.clone().unwrap_or_else(|| "assets".to_owned());
    let size = Size::new(window.width as f32, window.height as f32);
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: Some(primary), ..default() })
            .set(AssetPlugin { file_path: assets, ..default() }),
    );
    proxy.set((**app.world().resource::<EventLoopProxyWrapper>()).clone()).ok();
    let interface = Interface {
        ui: Ui::new(size, guipui::element::column()),
        cursorless: false,
        on_message: Box::new(on_message),
        each_frame,
        idle,
        incoming,
        closing,
        access: None,
        inspector: false,
    };
    if window.accessible {
        app.world_mut().get_resource_or_init::<ManageAccessibilityUpdates>().set(false);
        app.add_systems(PreUpdate, answer_access::<M>).add_systems(PostUpdate, announce::<M>.after(draw::<M>));
    }
    app.add_plugins(GuipuiPlugin)
        .insert_resource(if driven { WinitSettings::game() } else { WinitSettings::desktop_app() })
        .insert_resource(interface)
        .insert_resource(Opening(Some((root, window))))
        .add_systems(Startup, open::<M>)
        .add_systems(Update, (drive::<M>, steer_by_pad::<M>, interact::<M>, point::<M>).chain())
        .add_systems(Update, listen_for_pads.run_if(move || !driven))
        .add_systems(PostUpdate, draw::<M>.before(DrawSurfaces))
        .add_systems(Last, close::<M>);
    if let Some(setup) = setup {
        setup(&mut app);
    }
    app.run();
}

fn close<M: Clone + Send + Sync + 'static>(mut interface: ResMut<Interface<M>>, mut exits: MessageReader<AppExit>) {
    if exits.read().next().is_none() {
        return;
    }
    let Interface { ui, closing, .. } = &mut *interface;
    if let Some(mut closing) = closing.take() {
        closing(ui);
    }
}

fn open<M: Clone + Send + Sync + 'static>(
    mut commands: Commands,
    fonts: Res<GuipuiFonts>,
    mut interface: ResMut<Interface<M>>,
    mut opening: ResMut<Opening<M>>,
) {
    let Some((root, window)) = opening.0.take() else { return };
    let own = !window.fonts.is_empty();
    for font in window.fonts {
        fonts.0.load(font);
    }
    if window.system_fonts {
        fonts.0.load_system_fonts();
        if !own {
            let families: Vec<&str> = window.families.iter().map(String::as_str).collect();
            fonts.0.prefer(&families);
        }
    }
    let ui = &mut interface.ui;
    ui.set_measure(fonts.0.clone());
    ui.set_options(window.options);
    ui.set_hints(window.hints);
    interface.inspector = window.inspector;
    let ui = &mut interface.ui;
    ui.set_scrollbars(window.scrollbars.then(Scrollbars::default));
    #[cfg(not(target_arch = "wasm32"))]
    ui.set_platform(SystemClipboard);
    ui.set_root(root);
    let Ink { red, green, blue, .. } = window.background;
    let clear = ClearColorConfig::Custom(Color::srgb(red, green, blue));
    commands.spawn(surface_camera(RenderTarget::Window(WindowRef::Primary), 0, UI_LAYER, clear));
    commands.spawn((
        Surface { commands: Vec::new(), scale: 1.0, physical: UVec2::ONE, layer: UI_LAYER, order: 0 },
        RenderLayers::layer(UI_LAYER),
    ));
}

fn drive<M: Clone + Send + Sync + 'static>(
    mut interface: ResMut<Interface<M>>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
) {
    let Interface { ui, each_frame, idle, .. } = &mut *interface;
    if let Some(each_frame) = each_frame
        && each_frame(ui, time.elapsed_secs(), time.delta_secs())
    {
        exit.write(AppExit::Success);
    }
    if let Some(idle) = idle {
        idle(ui);
    }
    let arrived = interface.incoming_messages();
    interface.deliver(arrived);
}

fn answer_access<M: Clone + Send + Sync + 'static>(
    mut interface: ResMut<Interface<M>>,
    mut requests: MessageReader<ActionRequest>,
) {
    for request in requests.read() {
        let asked = interface.access.as_ref().and_then(|bridge| bridge.requested(&request.0));
        let Some((id, action)) = asked else { continue };
        if let Ok(response) = interface.ui.perform(id, &action) {
            interface.deliver(response.messages);
        }
    }
}

/// Bevy doesn't say when a screen reader has started afresh, so it's always given the whole tree.
fn announce<M: Clone + Send + Sync + 'static>(
    mut interface: ResMut<Interface<M>>,
    window: Single<(Entity, &bevy::window::Window), With<PrimaryWindow>>,
    requested: Res<AccessibilityRequested>,
    _main_thread: NonSendMarker,
) {
    if !requested.get() {
        return;
    }
    let (entity, window) = window.into_inner();
    let Interface { ui, access, .. } = &mut *interface;
    let bridge = access.get_or_insert_with(|| Bridge::new(entity.to_bits()));
    ACCESS_KIT_ADAPTERS.with_borrow_mut(|adapters| {
        let Some(adapter) = adapters.get_mut(&entity) else { return };
        adapter.update_if_active(|| {
            bridge.forget();
            bridge.update(ui, &window.title, window.scale_factor())
        });
    });
}

fn interact<M: Clone + Send + Sync + 'static>(
    mut interface: ResMut<Interface<M>>,
    mut pointer: PointerInput,
    time: Res<Time>,
) {
    for event in pointer.events() {
        if let Event::PointerDown { kind, .. } | Event::PointerMove { kind, .. } = &event {
            interface.cursorless = *kind == PointerKind::Touch;
        }
        let key = match &event {
            Event::Key(key) => Some(*key),
            _ => None,
        };
        if interface.handle(event) {
            continue;
        }
        if key == Some(Key::Function(12)) && interface.inspector {
            let inspecting = interface.ui.inspecting();
            interface.ui.set_inspect(!inspecting);
        } else if let Some(steered) = key.and_then(steer) {
            interface.handle(steered);
        }
    }
    let timed = interface.ui.tick(time.delta_secs());
    interface.deliver(timed);
}

const PAD_POLL_SECONDS: f64 = 1.0 / 60.0;

fn listen_for_pads(gamepads: Query<&Gamepad>, mut winit: ResMut<WinitSettings>) {
    let wanted = match gamepads.is_empty() {
        true => WinitSettings::desktop_app(),
        false => {
            let polled = UpdateMode::reactive(std::time::Duration::from_secs_f64(PAD_POLL_SECONDS));
            WinitSettings { focused_mode: polled, unfocused_mode: WinitSettings::desktop_app().unfocused_mode }
        }
    };
    if winit.focused_mode != wanted.focused_mode || winit.unfocused_mode != wanted.unfocused_mode {
        *winit = wanted;
    }
}

fn steer_by_pad<M: Clone + Send + Sync + 'static>(
    mut interface: ResMut<Interface<M>>,
    gamepads: Query<&Gamepad>,
    window: Single<&bevy::window::Window, With<PrimaryWindow>>,
    time: Res<Time>,
    mut held: Local<Held>,
) {
    // A controller is heard whichever application is in front, and may be playing a game there.
    if !window.focused {
        *held = Held::default();
        return;
    }
    let mut leant = None;
    let mut scroll = Vec2::ZERO;
    for gamepad in &gamepads {
        let stick = gamepad.left_stick();
        let pressed = |button: GamepadButton| gamepad.pressed(button);
        let direction = if pressed(GamepadButton::DPadUp) {
            Some(Direction::Up)
        } else if pressed(GamepadButton::DPadDown) {
            Some(Direction::Down)
        } else if pressed(GamepadButton::DPadLeft) {
            Some(Direction::Left)
        } else if pressed(GamepadButton::DPadRight) {
            Some(Direction::Right)
        } else {
            leaning(stick.x, stick.y)
        };
        leant = leant.or(direction);
        scroll += Vec2::new(gamepad.right_stick().x, -gamepad.right_stick().y);
        let buttons = [
            (GamepadButton::South, Event::Activate),
            (GamepadButton::East, Event::Back),
            (GamepadButton::North, Event::Menu),
        ];
        for (button, event) in buttons {
            if gamepad.just_pressed(button) {
                interface.handle(event);
            }
        }
    }
    if leant.is_some() {
        interface.cursorless = true;
    }
    if let Some(direction) = held.step(leant, time.delta_secs(), false) {
        interface.handle(Event::Nav(direction));
    }
    if scroll.length() > STICK_SLACK {
        let amount = scroll * STICK_SCROLL * time.delta_secs();
        interface.ui.scroll_focused_by(Point::new(amount.x, amount.y));
    }
}

fn point<M: Clone + Send + Sync + 'static>(
    mut interface: ResMut<Interface<M>>,
    window: Single<(Entity, &mut CursorOptions), With<PrimaryWindow>>,
    mut shown: Local<Cursor>,
    mut commands: Commands,
) {
    let (window, mut options) = window.into_inner();
    if options.visible == interface.cursorless {
        options.visible = !interface.cursorless;
    }
    let wanted = interface.ui.cursor();
    if wanted != *shown {
        *shown = wanted;
        commands.entity(window).insert(cursor_icon(wanted));
    }
}

fn draw<M: Clone + Send + Sync + 'static>(
    mut interface: ResMut<Interface<M>>,
    mut window: Single<&mut bevy::window::Window, With<PrimaryWindow>>,
    mut surface: Single<&mut Surface>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let ui = &mut interface.ui;
    let physical = UVec2::new(window.physical_width(), window.physical_height());
    if physical.x == 0 || physical.y == 0 {
        return;
    }
    let scale = window.scale_factor();
    ui.resize(Size::new(physical.x as f32 / scale, physical.y as f32 / scale));
    ui.set_pixel_snap(Some(scale));
    let caret = ui.caret_area();
    if window.ime_enabled != caret.is_some() {
        window.ime_enabled = caret.is_some();
    }
    if let Some(caret) = caret {
        let beside = Vec2::new(caret.x, caret.bottom());
        if window.ime_position != beside {
            window.ime_position = beside;
        }
    }
    let drawn = Surface { commands: ui.display_list(), scale, physical, layer: UI_LAYER, order: 0 };
    surface.set_if_neq(drawn);
    if ui.needs_frame() || ui.next_timer().is_some() {
        redraw.write(RequestRedraw);
    }
}
