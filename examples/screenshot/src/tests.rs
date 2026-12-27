use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{NaiveDate, NaiveDateTime};
use guipui::access::Role;
use guipui::element::Element;
use guipui::event::{Event, Key, Modifiers, PointerId, PointerKind, Response, Shortcut};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::image::{Pixmap, Textures};
use guipui::platform::Cursor;
use guipui::text::fonts::Fonts;
use guipui::ui::{Options, Ui};
use tempfile::{TempDir, tempdir};

use crate::app::{App, Effect, Kind, Msg, Notice, PANEL, Placement, Stage};
use crate::capture::fake::Fake;
use crate::capture::{Capture, Target};
use crate::display::PixelRect;
use crate::files::{load_thumb, read_png, record_gif, shoot};
use crate::picture::{blank, paste, stretch};
use crate::recorder::{Control, Plan};
use crate::settings::Settings;
use crate::shortcuts::{CAN_LISTEN, Quick};
use crate::view::{overlay, view};

const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };
const ALT: Modifiers = Modifiers { alt: true, ..Modifiers::NONE };
const ICON: Rect = Rect::new(2300.0, 0.0, 60.0, 48.0);

fn noon() -> NaiveDateTime {
    let day = NaiveDate::from_ymd_opt(2030, 4, 5).expect("a real day");
    day.and_hms_opt(12, 0, 9).expect("a real time")
}

fn shown(app: &App) -> Element<Msg> {
    match app.placement() {
        Placement::Cover { display } => overlay(app, display),
        _ => view(app),
    }
}

struct Rig {
    app: App,
    ui: Ui<Msg>,
    folder: TempDir,
    asked: Vec<Effect>,
}

impl Rig {
    fn new(fake: Fake) -> Rig {
        Rig::with(fake, Settings::default())
    }

    fn with(fake: Fake, settings: Settings) -> Rig {
        let folder = tempdir().expect("a folder is made");
        let captures = folder.path().join("Captures");
        fs::create_dir(&captures).expect("a folder is made");
        let mut app = App::new(Arc::new(fake), settings, captures);
        app.home = Some(folder.path().to_owned());
        let options = Options { tab_moves_focus: true, ..Options::default() };
        let ui = Ui::new(PANEL, view(&app)).with_options(options);
        Rig { app, ui, folder, asked: Vec::new() }
    }

    fn opened(fake: Fake) -> Rig {
        let mut rig = Rig::new(fake);
        rig.send(Msg::Tray(Some(ICON)));
        rig
    }

    fn size(&self) -> Size {
        match self.app.placement() {
            Placement::Small { size, .. } => size,
            Placement::Cover { display } => self.app.displays[display].logical(),
            Placement::Hidden | Placement::Away => PANEL,
        }
    }

    fn send(&mut self, message: Msg) {
        for effect in self.app.update(message) {
            match effect {
                Effect::Shoot(target) => {
                    let folder = self.app.folder();
                    let done = shoot(&*self.app.capture, &self.app.displays, target, &folder, noon());
                    self.asked.push(Effect::Shoot(target));
                    self.send(Msg::Shot(done));
                }
                other => self.asked.push(other),
            }
        }
        self.ui.resize(self.size());
        self.ui.set_root(shown(&self.app));
    }

    fn answer(&mut self, response: Response<Msg>) {
        for message in response.messages {
            self.send(message);
        }
    }

    fn press(&mut self, role: Role, name: &str) {
        let response = self.ui.activate_role(role, name);
        self.answer(response);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let held = self.ui.handle(Event::Modifiers(modifiers));
        self.answer(held);
        let response = self.ui.press(key);
        let taken = response.consumed;
        self.answer(response);
        let steered = match key {
            Key::Enter => Event::Activate,
            Key::Escape => Event::Back,
            _ => return,
        };
        if !taken {
            let response = self.ui.handle(steered);
            self.answer(response);
        }
    }

    fn mouse(&mut self, points: &[Point]) {
        let pointer = PointerId::MOUSE;
        let kind = PointerKind::Mouse;
        let (first, last) = (points[0], points[points.len() - 1]);
        let mut events = vec![Event::PointerDown { pointer, position: first, kind }];
        events.extend(points.iter().map(|at| Event::PointerMove { pointer, position: *at, kind }));
        events.push(Event::PointerUp { pointer, position: last });
        for event in events {
            let response = self.ui.handle(event);
            self.answer(response);
        }
    }

    fn area(&self) -> Option<Rect> {
        let Stage::Select { selection, .. } = &self.app.stage else { return None };
        selection.area()
    }

    fn says(&mut self, words: &str) -> bool {
        self.ui.visible_texts().iter().any(|text| text.contains(words))
    }

    fn last_effect(&self) -> &Effect {
        self.asked.last().expect("something was asked for")
    }
}

#[test]
fn an_area_is_drawn_adjusted_and_taken() {
    let mut rig = Rig::opened(Fake::pair());
    rig.press(Role::Button, "Area");
    assert_eq!(rig.app.placement(), Placement::Cover { display: 0 });
    rig.key(Key::Enter, Modifiers::NONE);
    assert!(matches!(rig.app.stage, Stage::Select { .. }), "there's nothing to take yet");

    rig.mouse(&[Point::new(200.0, 200.0), Point::new(300.0, 260.0), Point::new(500.0, 400.0)]);
    assert_eq!(rig.area(), Some(Rect::new(200.0, 200.0, 300.0, 200.0)));
    assert!(rig.says("600 \u{d7} 400"), "the size is in the picture's own pixels");

    rig.mouse(&[Point::new(500.0, 300.0), Point::new(540.0, 330.0)]);
    assert_eq!(rig.area(), Some(Rect::new(200.0, 200.0, 340.0, 200.0)), "the right edge");
    rig.mouse(&[Point::new(200.0, 200.0), Point::new(180.0, 190.0)]);
    assert_eq!(rig.area(), Some(Rect::new(180.0, 190.0, 360.0, 210.0)), "the top left corner");
    rig.mouse(&[Point::new(300.0, 300.0), Point::new(310.0, 310.0)]);
    assert_eq!(rig.area(), Some(Rect::new(190.0, 200.0, 360.0, 210.0)), "all of it");

    rig.key(Key::Enter, Modifiers::NONE);
    let area = PixelRect { x: 380, y: 400, width: 720, height: 420 };
    assert!(rig.asked.contains(&Effect::Shoot(Target::Area { display: 1, area })));
    assert_eq!(rig.app.stage, Stage::Panel);
    let saved = rig.app.shown.clone().expect("it's shown");
    let picture = read_png(&saved).expect("it was saved");
    assert_eq!((picture.width, picture.height), (720, 420));
    assert!(rig.says("720 \u{d7} 420 pixels"));
}

#[test]
fn an_area_can_be_chosen_with_only_a_keyboard() {
    let mut rig = Rig::opened(Fake::pair());
    rig.press(Role::Button, "Area");
    rig.key(Key::Down, Modifiers::NONE);
    let start = rig.area().expect("it starts in the middle");
    rig.key(Key::Right, Modifiers::NONE);
    rig.key(Key::Down, SHIFT);
    assert_eq!(rig.area(), Some(Rect::new(start.x + 0.5, start.y + 5.0, start.width, start.height)));
    rig.key(Key::Right, ALT);
    assert_eq!(rig.area().map(|area| area.width), Some(start.width + 0.5));

    let edge = rig.ui.access_tree().into_iter().find(|node| node.name.starts_with("Left edge"));
    rig.ui.set_focus(edge.map(|node| node.id));
    rig.key(Key::Left, Modifiers::NONE);
    rig.key(Key::Left, SHIFT);
    let area = rig.area().expect("it's still there");
    assert_eq!((area.x, area.width), (start.x + 0.5 - 5.5, start.width + 0.5 + 5.5), "only that edge moves");

    rig.key(Key::Escape, Modifiers::NONE);
    assert_eq!(rig.app.stage, Stage::Panel);
    assert_eq!(rig.asked.iter().filter(|effect| matches!(effect, Effect::Shoot(_))).count(), 0);
}

#[test]
fn every_part_of_the_area_shows_what_dragging_it_does() {
    let mut rig = Rig::opened(Fake::single());
    rig.press(Role::Button, "Area");
    rig.mouse(&[Point::new(200.0, 200.0), Point::new(500.0, 400.0)]);
    let over = [
        (Point::new(100.0, 100.0), Cursor::Crosshair),
        (Point::new(350.0, 300.0), Cursor::Move),
        (Point::new(200.0, 250.0), Cursor::ResizeHorizontal),
        (Point::new(300.0, 400.0), Cursor::ResizeVertical),
        (Point::new(500.0, 400.0), Cursor::ResizeFalling),
        (Point::new(500.0, 200.0), Cursor::ResizeRising),
    ];
    for (at, cursor) in over {
        let moved = Event::PointerMove { pointer: PointerId::MOUSE, position: at, kind: PointerKind::Mouse };
        let response = rig.ui.handle(moved);
        rig.answer(response);
        assert_eq!(rig.ui.cursor(), cursor, "at {at:?}");
    }
}

#[test]
fn every_display_is_covered_and_an_area_begins_on_any_of_them() {
    let mut rig = Rig::opened(Fake::pair());
    rig.press(Role::Button, "Area");
    let other = |rig: &Rig, display: usize| {
        let root = overlay(&rig.app, display);
        Ui::new(rig.app.displays[display].logical(), root)
    };
    let invites = |ui: &mut Ui<Msg>| ui.visible_texts().iter().any(|text| text.contains("Drag over what you want"));
    assert!(invites(&mut other(&rig, 0)) && invites(&mut other(&rig, 1)));

    let mut side = other(&rig, 1);
    let pointer = PointerId::MOUSE;
    let kind = PointerKind::Mouse;
    let down = side.handle(Event::PointerDown { pointer, position: Point::new(100.0, 100.0), kind });
    let moved = side.handle(Event::PointerMove { pointer, position: Point::new(400.0, 300.0), kind });
    let up = side.handle(Event::PointerUp { pointer, position: Point::new(400.0, 300.0) });
    [down, moved, up].into_iter().for_each(|response| rig.answer(response));
    assert_eq!(rig.app.placement(), Placement::Cover { display: 1 });
    assert_eq!(rig.area(), Some(Rect::new(100.0, 100.0, 300.0, 200.0)));
    assert!(other(&rig, 0).visible_texts().is_empty(), "the first display only waits");

    rig.mouse(&[Point::new(500.0, 500.0), Point::new(600.0, 600.0)]);
    rig.press(Role::Button, "Take picture");
    let taken = |effect: &Effect| matches!(effect, Effect::Shoot(Target::Area { display: 2, .. }));
    assert!(rig.asked.iter().any(taken));
}

#[test]
fn windows_are_picked_from_the_display_being_shown() {
    let mut rig = Rig::opened(Fake::pair());
    rig.press(Role::Button, "Window");
    let names = |rig: &mut Rig| -> Vec<String> {
        let tree = rig.ui.access_tree();
        let windows = tree.into_iter().filter(|node| node.key.as_ref().is_some_and(|key| key.starts_with("window-")));
        windows.map(|node| node.name).collect()
    };
    assert_eq!(names(&mut rig), ["Weather: This week", "Garden: Watering plan"], "the front one last");
    rig.press(Role::Button, "Next display");
    assert_eq!(rig.app.placement(), Placement::Cover { display: 1 });
    assert_eq!(names(&mut rig), ["Notes: Shopping"]);
    rig.press(Role::Button, "Next display");
    let response = rig.ui.click(Point::new(700.0, 400.0));
    rig.answer(response);
    assert!(rig.asked.contains(&Effect::Shoot(Target::Window(11))), "the one in front where they overlap");
}

#[test]
fn a_display_or_everything_is_taken_at_once() {
    let mut rig = Rig::opened(Fake::pair());
    rig.press(Role::Button, "Display");
    rig.press(Role::MenuItem, "Desk (1920 \u{d7} 1080)");
    assert!(rig.asked.contains(&Effect::Shoot(Target::Display(2))));
    rig.press(Role::Button, "Everything");
    assert!(rig.asked.contains(&Effect::Shoot(Target::Everything)));
    assert_eq!(fs::read_dir(rig.app.folder()).expect("it lists").count(), 2);

    let mut rig = Rig::opened(Fake::single());
    rig.press(Role::Button, "Display");
    assert!(rig.asked.contains(&Effect::Shoot(Target::Display(1))), "with one there's nothing to ask");
}

#[test]
fn a_delay_counts_down_and_can_be_skipped_or_cancelled() {
    let mut rig = Rig::opened(Fake::single());
    rig.press(Role::Button, "Wait 3 seconds");
    rig.press(Role::Button, "Everything");
    assert_eq!(rig.last_effect(), &Effect::StartClock(1));
    assert_eq!(rig.app.tray_words().as_deref(), Some("3"));
    rig.send(Msg::Tick { run: 1, elapsed: Duration::from_millis(1200) });
    assert!(rig.says("2"));
    rig.press(Role::Button, "Cancel");
    assert_eq!(rig.app.stage, Stage::Panel);

    rig.press(Role::Button, "Everything");
    rig.send(Msg::Tick { run: 1, elapsed: Duration::from_secs(9) });
    assert!(matches!(rig.app.stage, Stage::Countdown { .. }), "a tick from the one that was cancelled is ignored");
    rig.send(Msg::Tick { run: 2, elapsed: Duration::from_secs(3) });
    assert!(rig.asked.contains(&Effect::Shoot(Target::Everything)));

    rig.asked.clear();
    rig.press(Role::Button, "Everything");
    rig.press(Role::Button, "Now");
    assert!(rig.asked.contains(&Effect::Shoot(Target::Everything)));
}

fn begin_recording(rig: &mut Rig) -> Plan {
    rig.press(Role::Tab, "GIF");
    rig.press(Role::Button, "20 frames a second");
    rig.press(Role::Button, "Stop after 10 seconds");
    rig.press(Role::Button, "Choose an area to record");
    rig.mouse(&[Point::new(300.0, 200.0), Point::new(420.0, 280.0)]);
    rig.press(Role::Button, "Record GIF");
    let Effect::Record(plan) = *rig.last_effect() else { panic!("it isn't recording: {:?}", rig.asked) };
    plan
}

#[test]
fn an_area_is_recorded_until_stopped() {
    let mut rig = Rig::opened(Fake::single().moving());
    let plan = begin_recording(&mut rig);
    let area = PixelRect { x: 600, y: 400, width: 240, height: 160 };
    let limit = Duration::from_secs(10);
    assert_eq!(plan, Plan { display: 1, area, scale: 2.0, fps: 20, limit, full: false });
    rig.send(Msg::Progress(Duration::from_millis(7300)));
    assert!(rig.says("0:07") && rig.says("of 0:10"));
    assert_eq!(rig.app.tray_words().as_deref(), Some("0:07"));
    rig.press(Role::Button, "Stop");
    assert_eq!(rig.last_effect(), &Effect::StopRecording);
    assert!(rig.says("Finishing the GIF"));
    rig.press(Role::Button, "Choose an area to record");
    assert_eq!(rig.app.stage, Stage::Panel, "one at a time");

    let short = Plan { limit: Duration::from_millis(300), ..plan };
    let (folder, capture) = (rig.app.folder(), rig.app.capture.clone());
    let done = record_gif(&*capture, &short, &folder, noon(), &Control::default(), &|_| {});
    rig.press(Role::Button, "Quit");
    assert_eq!(rig.last_effect(), &Effect::StopRecording, "it waits for the file");
    rig.send(Msg::Recorded(done));
    assert_eq!(rig.asked[rig.asked.len() - 2..], [Effect::Save, Effect::Quit]);
    assert!(rig.says("GIF, first frame, 120 \u{d7} 80 pixels"));
    let copy = rig.ui.by_role(Role::Button, "Copy");
    assert!(copy.disabled, "only pictures go to the clipboard");
}

#[test]
fn a_recording_thrown_away_leaves_nothing() {
    let mut rig = Rig::opened(Fake::single().moving());
    let plan = begin_recording(&mut rig);
    rig.press(Role::Button, "Throw the recording away");
    assert_eq!(rig.last_effect(), &Effect::DiscardRecording);
    let control = Control::default();
    control.discard();
    let (folder, capture) = (rig.app.folder(), rig.app.capture.clone());
    let done = record_gif(&*capture, &plan, &folder, noon(), &control, &|_| {});
    rig.send(Msg::Recorded(done));
    assert!(rig.says("thrown away"));
    assert_eq!(fs::read_dir(rig.app.folder()).expect("it lists").count(), 0);
}

#[test]
fn pressing_the_icon_does_what_makes_sense_at_the_time() {
    let mut rig = Rig::opened(Fake::pair());
    let Placement::Small { display, corner, focus, .. } = rig.app.placement() else { panic!("the panel is open") };
    assert_eq!((display, corner, focus), (0, Point::new(1165.0 - PANEL.width * 0.5, 30.0), true));
    rig.send(Msg::Tray(Some(ICON)));
    assert_eq!(rig.app.placement(), Placement::Hidden);
    rig.send(Msg::Tray(Some(Rect::new(3000.0, -200.0, 30.0, 24.0))));
    assert!(matches!(rig.app.placement(), Placement::Small { display: 1, .. }), "on the other display");
    rig.send(Msg::Blurred);
    assert_eq!(rig.app.placement(), Placement::Hidden);
    rig.send(Msg::Tray(Some(ICON)));
    begin_recording(&mut rig);
    rig.send(Msg::Tray(Some(ICON)));
    assert_eq!(rig.last_effect(), &Effect::StopRecording);
}

#[test]
fn a_shortcut_starts_from_anywhere_and_giving_up_goes_back_there() {
    let mut rig = Rig::new(Fake::pair());
    rig.send(Msg::Quick(Quick::Area));
    assert!(matches!(rig.app.stage, Stage::Select { .. }));
    rig.key(Key::Escape, Modifiers::NONE);
    assert_eq!(rig.app.stage, Stage::Hidden, "the panel was never open");
    rig.send(Msg::Quick(Quick::Window));
    assert!(matches!(rig.app.stage, Stage::Windows { .. }));
    rig.send(Msg::Quick(Quick::Window));
    assert_eq!(rig.app.stage, Stage::Hidden, "pressed again, it gives up");
    rig.send(Msg::Quick(Quick::Everything));
    assert!(rig.asked.contains(&Effect::Shoot(Target::Everything)));
    assert_eq!(rig.app.stage, Stage::Panel, "to show what was taken");
    rig.send(Msg::Quick(Quick::Area));
    rig.key(Key::Escape, Modifiers::NONE);
    assert_eq!(rig.app.stage, Stage::Panel, "begun from the panel");
}

#[test]
fn a_shortcut_stops_a_recording_and_waits_for_it_to_be_written() {
    let mut rig = Rig::opened(Fake::pair());
    begin_recording(&mut rig);
    rig.send(Msg::Quick(Quick::Gif));
    assert_eq!(rig.last_effect(), &Effect::StopRecording);
    rig.send(Msg::Quick(Quick::Gif));
    assert_eq!(rig.app.stage, Stage::Panel, "nothing new begins yet");
}

#[test]
fn a_shortcut_without_permission_opens_the_panel_to_say_so() {
    let mut rig = Rig::new(Fake::refused());
    rig.send(Msg::Quick(Quick::Area));
    assert_eq!((&rig.app.stage, &rig.app.notice), (&Stage::Panel, &Some(Notice::NoPermission)));
}

#[test]
fn shortcuts_are_changed_in_the_panel_and_kept() {
    if !CAN_LISTEN {
        return;
    }
    let mut rig = Rig::opened(Fake::pair());
    rig.press(Role::Button, "Shortcuts");
    assert!(rig.says("Take an area"));
    let changed = Shortcut::main(Key::Character('9')).control().alt();
    let mut keymap = rig.app.keymap.clone();
    keymap.set("area", Some(changed));
    rig.send(Msg::Remap(keymap));
    assert_eq!(rig.last_effect(), &Effect::Save);
    assert!(rig.app.shortcuts().contains(&(Quick::Area, changed)));
    let again = App::new(rig.app.capture.clone(), rig.app.settings.clone(), rig.app.folder());
    assert_eq!(again.shortcuts(), rig.app.shortcuts());
    rig.send(Msg::Unheard(vec![(Quick::Area, "it's already in use".to_owned())]));
    assert!(rig.says("no working shortcut"));
    rig.press(Role::Button, "Done");
    assert!(rig.says("Saving in"));
}

#[test]
fn a_missing_permission_says_what_to_do_and_takes_nothing() {
    let mut rig = Rig::opened(Fake::refused());
    for name in ["Area", "Window", "Everything"] {
        rig.press(Role::Button, name);
        assert_eq!(rig.app.stage, Stage::Panel);
        assert_eq!(rig.app.notice, Some(Notice::NoPermission));
    }
    assert!(rig.says("System Settings"));
    assert!(rig.asked.is_empty(), "nothing asks the system until the user does");
    rig.press(Role::Button, "Ask macOS");
    rig.press(Role::Button, "Open Settings");
    assert_eq!(rig.asked, [Effect::AskPermission, Effect::OpenPermission]);
}

#[test]
fn the_folder_follows_the_system_until_one_is_chosen() {
    let mut rig = Rig::opened(Fake::single());
    assert!(rig.says("as the system does") && rig.says("~/Captures"));
    rig.press(Role::Button, "Change");
    assert_eq!(rig.app.placement(), Placement::Away);
    let system = rig.app.folder();
    assert_eq!(rig.last_effect(), &Effect::PickFolder(system.clone()));
    let own = tempdir().expect("a folder is made");
    rig.send(Msg::Picked(Some(own.path().to_owned())));
    assert_eq!(rig.last_effect(), &Effect::Save);
    rig.press(Role::Button, "Everything");
    assert_eq!(rig.app.shown.as_deref().and_then(Path::parent), Some(own.path()));
    rig.press(Role::Button, "Reset");
    assert_eq!(rig.app.folder(), system);
    rig.press(Role::Button, "Change");
    rig.send(Msg::Picked(None));
    assert_eq!((rig.app.folder(), &rig.app.stage), (system, &Stage::Panel), "closing the picker changes nothing");
}

#[test]
fn recent_captures_are_shown_copied_and_revealed_and_missing_ones_go() {
    let mut rig = Rig::opened(Fake::single());
    rig.press(Role::Button, "Everything");
    rig.press(Role::Button, "Display");
    let newest = rig.app.shown.clone().expect("it's shown");
    let older = rig.app.settings.recent[1].clone();
    rig.press(Role::ListItem, "Screenshot 2030-04-05 at 12.00.09");
    assert_eq!(rig.app.shown.as_ref(), Some(&older));
    rig.press(Role::Button, "Copy");
    assert_eq!(rig.last_effect(), &Effect::Copy(older.clone()));
    let reveal = rig.ui.access_tree().into_iter().find(|node| node.key.as_deref() == Some("reveal"));
    rig.press(Role::Button, &reveal.expect("there's a button").name);
    assert_eq!(rig.last_effect(), &Effect::Reveal(older.clone()));
    fs::remove_file(&older).expect("it goes");
    rig.send(Msg::Loaded(older.clone(), load_thumb(&older)));
    assert_eq!(rig.app.settings.recent.as_slice(), std::slice::from_ref(&newest));
    assert_eq!(rig.app.shown, Some(newest));
}

#[test]
fn a_folder_that_has_gone_is_told_in_the_panel() {
    let mut rig = Rig::opened(Fake::single());
    rig.app.settings.folder = Some(rig.folder.path().join("unplugged"));
    rig.press(Role::Button, "Everything");
    assert!(rig.says("isn't there. Choose another folder."));
    rig.press(Role::Button, "Dismiss");
    assert_eq!(rig.app.notice, None);
}

#[test]
fn everything_that_can_be_focused_has_a_name() {
    let mut rig = Rig::opened(Fake::pair());
    let check = |rig: &mut Rig, place: &str| {
        for node in rig.ui.access_tree().into_iter().filter(|node| node.focusable) {
            assert!(!node.name.trim().is_empty(), "a {:?} in the {place} has no name", node.role);
        }
    };
    check(&mut rig, "panel");
    rig.press(Role::Tab, "GIF");
    check(&mut rig, "GIF panel");
    rig.press(Role::Button, "Choose an area to record");
    rig.key(Key::Down, Modifiers::NONE);
    check(&mut rig, "overlay");
    rig.press(Role::Button, "Record GIF");
    check(&mut rig, "bar");
}

fn over_desktop(picture: Pixmap, fake: &Fake, display: usize, corner: Point) -> Pixmap {
    let displays = fake.displays();
    let on = &displays[display];
    let mut behind = fake.display(on.id).expect("a display is taken");
    let (left, top) = ((corner.x * on.density()) as u32, (corner.y * on.density()) as u32);
    let mut shown = blank(behind.width, behind.height);
    paste(&mut shown, &picture.to_straight(), left, top);
    for (under, over) in behind.data.as_chunks_mut::<4>().0.iter_mut().zip(shown.data.as_chunks::<4>().0) {
        let alpha = u32::from(over[3]);
        for channel in 0..3 {
            under[channel] =
                ((u32::from(over[channel]) * alpha + u32::from(under[channel]) * (255 - alpha)) / 255) as u8;
        }
    }
    behind
}

struct Album {
    folder: PathBuf,
    fonts: Fonts,
    fake: Fake,
}

impl Album {
    fn take(&self, rig: &mut Rig, name: &str) {
        rig.ui.set_measure(self.fonts.clone());
        // Transitions begin when they're first drawn.
        rig.ui.display_list();
        rig.ui.run(0.6);
        let picture = rig.ui.render(2.0, &self.fonts, &Textures::new());
        let corner = match rig.app.placement() {
            Placement::Small { corner, .. } => corner,
            _ => Point::ZERO,
        };
        let whole = over_desktop(picture, &self.fake, 0, corner);
        let small = stretch(whole, 1440, 900);
        small.save_png(self.folder.join(format!("{name}.png"))).expect("the picture saves");
    }
}

#[test]
fn it_draws() {
    let Some(folder) = std::env::var_os("SCREENSHOT_SHOT").map(PathBuf::from) else { return };
    fs::create_dir_all(&folder).expect("the folder is made");
    let fonts = Fonts::new();
    fonts.load_system_fonts();
    let album = Album { folder, fonts, fake: Fake::pair() };
    for light in [false, true] {
        let end = if light { "light" } else { "dark" };
        let mut rig = Rig::with(Fake::pair().moving(), Settings { light, ..Settings::default() });
        rig.send(Msg::Tray(Some(ICON)));
        album.take(&mut rig, &format!("empty-{end}"));
        rig.press(Role::Button, "Everything");
        rig.send(Msg::Tray(Some(ICON)));
        rig.send(Msg::Tray(Some(ICON)));
        rig.app.update(Msg::Area);
        let shots = [Target::Window(11), Target::Display(1), Target::Window(12)];
        for target in shots {
            let saved = shoot(&*rig.app.capture, &rig.app.displays, target, &rig.app.folder(), noon());
            rig.send(Msg::Shot(saved));
        }
        rig.app.notice = None;
        rig.send(Msg::Tray(Some(ICON)));
        rig.send(Msg::Tray(Some(ICON)));
        album.take(&mut rig, &format!("panel-{end}"));
        rig.send(Msg::Shortcuts(true));
        album.take(&mut rig, &format!("shortcuts-{end}"));
        rig.send(Msg::Unheard(vec![(Quick::Gif, "it's already in use".to_owned())]));
        album.take(&mut rig, &format!("unheard-{end}"));
        rig.send(Msg::Shortcuts(false));
        rig.send(Msg::Kind(Kind::Gif));
        album.take(&mut rig, &format!("gif-{end}"));
        rig.app.notice = Some(Notice::NoPermission);
        rig.send(Msg::Kind(Kind::Picture));
        album.take(&mut rig, &format!("permission-{end}"));
        rig.send(Msg::Dismiss);
        rig.press(Role::Button, "Display");
        album.take(&mut rig, &format!("displays-{end}"));
        rig.key(Key::Escape, Modifiers::NONE);
        rig.press(Role::Button, "Area");
        album.take(&mut rig, &format!("start-{end}"));
        rig.mouse(&[Point::new(170.0, 140.0), Point::new(820.0, 590.0)]);
        album.take(&mut rig, &format!("area-{end}"));
        rig.key(Key::Escape, Modifiers::NONE);
        rig.press(Role::Button, "Window");
        rig.ui.focus_key("window-12");
        rig.send(Msg::Lit(12, true));
        rig.ui.focus_key("window-12");
        album.take(&mut rig, &format!("window-{end}"));
        rig.key(Key::Escape, Modifiers::NONE);
        rig.press(Role::Button, "Wait 5 seconds");
        rig.press(Role::Button, "Everything");
        rig.send(Msg::Tick { run: 1, elapsed: Duration::from_millis(1600) });
        album.take(&mut rig, &format!("countdown-{end}"));
        rig.key(Key::Escape, Modifiers::NONE);
        rig.press(Role::Button, "No delay");
        begin_recording(&mut rig);
        rig.send(Msg::Progress(Duration::from_millis(4300)));
        album.take(&mut rig, &format!("recording-{end}"));
    }
}
