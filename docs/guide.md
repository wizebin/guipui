# Using guipui in a project

## Start a project

`cargo guipui` makes one that runs on a desk, in a browser and on phones, and follows the system's light and dark:

```sh
cargo install --git https://github.com/wizebin/guipui --tag v0.18.0 cargo-guipui
cargo guipui new todo
```

Or begin with a `Cargo.toml` of your own, as the rest of this page does:

```toml
[package]
name = "todo"
version = "0.1.0"
edition = "2024"

[dependencies]
guipui = { git = "https://github.com/wizebin/guipui", tag = "v0.18.0" }
guipui-widgets = { git = "https://github.com/wizebin/guipui", tag = "v0.18.0" }
guipui-window = { git = "https://github.com/wizebin/guipui", tag = "v0.18.0" }

[dev-dependencies]
guipui = { git = "https://github.com/wizebin/guipui", tag = "v0.18.0", features = ["testing"] }
```

In a workspace, put these in `[workspace.dependencies]` and use `guipui.workspace = true` in each package, so there's one
place to change the version. Every guipui crate in a project has to use the same tag: two tags are two different libraries
to cargo, and their types don't mix.

If `cargo tree -d` lists `skrifa` more than once, `cargo update -p skrifa@<the newer> --precise 0.39.0` builds it once.

| You're making | Use |
| --- | --- |
| A desktop application | `guipui`, `guipui-window`, and `guipui-widgets` for ready-made controls |
| An application with a Bevy scene in it | `guipui`, `guipui-bevy-window`, `guipui-widgets` |
| The interface of a Bevy game | `guipui`, `guipui-bevy` |
| A 2D game, a simulation, or drawings of your own | `guipui`, `guipui-window`, `guipui-2d` |
| A 3D game, or anything with 3D scenes | `guipui`, `guipui-window`, `guipui-model`, and `guipui-wgpu` for more than a model by itself |
| Something with sound | `guipui-sound` as well |
| Something for phones or the web | the same, and [`cargo guipui`](mobile.md) to make, run and build it |
| A Mac application, to open from Finder | the same, and [`cargo guipui build mac`](mac.md) |
| Something with its own wgpu renderer | `guipui`, `guipui-wgpu` |

## A whole application

An application is some state, a message for each thing that can happen, a `view` that turns the state into elements,
and an `update` that answers messages.

`src/main.rs`:

```rust
use guipui::element::{Element, column, row, scroll, text};
use guipui::style::Length;
use guipui::ui::Ui;
use guipui_widgets::controls::{Tone, button, checkbox, field};
use guipui_widgets::theme::Theme;
use guipui_window::{RunError, Window, run};

const THEME: Theme = Theme::DARK;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Typed(String),
    Add,
    Toggle(usize),
}

struct Task {
    title: String,
    done: bool,
}

#[derive(Default)]
struct App {
    draft: String,
    tasks: Vec<Task>,
}

impl App {
    fn update(&mut self, message: Msg) {
        match message {
            Msg::Typed(text) => self.draft = text,
            Msg::Add if self.draft.trim().is_empty() => {}
            Msg::Add => self.tasks.push(Task {
                title: std::mem::take(&mut self.draft),
                done: false,
            }),
            Msg::Toggle(index) => self.tasks[index].done = !self.tasks[index].done,
        }
    }
}

fn view(app: &App) -> Element<Msg> {
    let left = app.tasks.iter().filter(|task| !task.done).count();
    let tasks = app.tasks.iter().enumerate().map(|(index, task)| {
        checkbox(&THEME, task.done, task.title.as_str())
            .key(format!("task-{index}"))
            .on_press(Msg::Toggle(index))
    });
    column()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .pad(24)
        .gap(12)
        .provide(THEME)
        .background(THEME.background)
        .child(text(format!("{left} to do")).color(THEME.text))
        .child(
            row()
                .width(Length::Fill(1.0))
                .gap(8)
                .child(
                    field(&THEME, app.draft.as_str())
                        .key("draft")
                        .width(Length::Fill(1.0))
                        .placeholder("What needs doing?")
                        .on_change(|text| Msg::Typed(text.to_owned()))
                        .on_submit(Msg::Add),
                )
                .child(
                    button(&THEME, "Add", Tone::Primary)
                        .key("add")
                        .on_press(Msg::Add),
                ),
        )
        .child(
            scroll()
                .size(Length::Fill(1.0), Length::Fill(1.0))
                .gap(8)
                .children(tasks),
        )
}

fn main() -> Result<(), RunError> {
    let mut app = App::default();
    let root = view(&app);
    let window = Window {
        title: "To do".to_owned(),
        width: 480,
        height: 640,
        background: THEME.background,
        ..Window::default()
    };
    run(window, root, move |ui: &mut Ui<Msg>, message| {
        app.update(message);
        ui.set_root(view(&app));
    })
}

#[cfg(test)]
mod tests;
```

`cargo run` opens it. The parts worth knowing:

- **The interface only changes when you give it a new root.** `run` hands you each message; change the state, then call
  `ui.set_root(view(&app))`. Only what differs is laid out and drawn again.
- **Give a `.key(..)` to whatever repeats, moves or is tested.** Focus, scrolling and component state follow the key. If
  rows can be removed or reordered, key them by an id of their own and not by their place in the list.
  A page that's laid out in another way when there's little room keeps what was typed in it if it has a key, whichever component shows it.
  An iPhone that folds lays an application out both ways each time it's left.
- **The application holds the text of a field.** `on_change` says what it would become; it changes when the next `view`
  shows it.
- **The look is a `Theme` you hand on.** `THEME` here is a constant, so `view` can use it anywhere. One people can change
  belongs in the application: pass `&app.theme` to what draws, and `.provide(app.theme)` on the root for components, which
  read it with `theme(cx)`. Without one provided they follow the system.
- **State only one part of the page cares about**, such as whether a menu is open, can live in a component with
  `cx.state(..)` and stay out of the app. See [Components](reference.md#components).

## Test it

The `testing` feature drives the interface as a person would, with no window or GPU.

`src/tests.rs`:

```rust
use guipui::access::Role;
use guipui::geometry::Size;
use guipui::ui::Ui;

use crate::{App, Msg, view};

fn answer(app: &mut App, ui: &mut Ui<Msg>, messages: Vec<Msg>) {
    for message in messages {
        app.update(message);
        ui.set_root(view(app));
    }
}

#[test]
fn a_task_is_added_and_ticked_off() {
    let mut app = App::default();
    let mut ui = Ui::new(Size::new(480.0, 640.0), view(&app));

    ui.focus_key("draft");
    let typed = ui.type_text("Water the plants");
    answer(&mut app, &mut ui, typed.messages);
    let added = ui.activate_role(Role::Button, "Add");
    answer(&mut app, &mut ui, added.messages);
    assert!(ui.visible_texts().iter().any(|text| text == "1 to do"));

    let ticked = ui.click_key("task-0");
    answer(&mut app, &mut ui, ticked.messages);
    assert!(ui.visible_texts().iter().any(|text| text == "0 to do"));
}
```

[`Ui`](https://guipui.com/docs/guipui/ui/struct.Ui.html) lists everything a test can do: what's marked `testing` needs that
feature. To look at a screen, have a test save a picture of it, which
needs no window either (`GUIPUI_SHOT=<png>` saves what a real window shows, once it has drawn for a moment, and
`Request::SavePicture` whenever you ask). Add this to the tests and run `TODO_SHOT=shot.png cargo test it_draws`:

```rust
use guipui::paint::image::Textures;
use guipui_window::Window;

#[test]
fn it_draws() {
    let Ok(path) = std::env::var("TODO_SHOT") else { return };
    let mut app = App::default();
    app.update(Msg::Typed("Water the plants".to_owned()));
    app.update(Msg::Add);
    let fonts = Window::default().load_fonts();
    let mut ui = Ui::new(Size::new(480.0, 640.0), view(&app)).with_measure(fonts.clone());
    ui.run(0.5);
    ui.render(2.0, &fonts, &Textures::new()).save_png(path).expect("the picture saves");
}
```

## A larger one

[`examples/contacts`](https://github.com/wizebin/guipui/tree/main/examples/contacts) is a list of people that can be searched and added to, kept in a file. It has what the first one
lacks: work done in the background, a list of any length, and a dialog that checks what's typed.

`run_app` takes an `App`, which is `view` and `update` as before, and a method for anything else an application might
want to hear of. It's made by a closure that's given a `Handle`, for sending it messages from any thread:

```rust
impl guipui_window::app::App for App {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        view(self)
    }

    fn update(&mut self, message: Msg, ui: &mut Ui<Msg>) {
        self.take(message, ui);
    }
}

fn main() -> Result<(), RunError> {
    let window = Window { title: "Contacts".to_owned(), width: 480, height: 640, ..Window::default() };
    run_app(window, |handle, _| App::new("contacts.txt".into(), handle))
}
```

**Loading and saving.** Slow work goes to the handle, which sends a message when it's done. The window is drawn
meanwhile, so keep what it should say, here a `Status`, in the application:

```rust
handle.work(move || Msg::Loaded(load(&path).map_err(told)));
```

Saving is different: with a thread for each, two saves close together can finish in the wrong order and leave the older
list in the file. So one thread does all of them, and only bothers with the newest that's waiting:

```rust
while let Ok(people) = lists.recv() {
    let newest = lists.try_iter().last().unwrap_or(people);
    told(save(&path, &newest));
}
```

`Saver` in the example keeps that thread, and `closing` waits for it to finish.

An error is a message like any other. This one turns adding off, or an empty list could be saved over a file that only
couldn't be read.

**A list that's searched.** `list` makes only the rows in view, from their place in what was found:

```rust
let (people, found) = (app.people.clone(), app.found());
list(found.len(), ROW, move |place| person(found[place], &people[found[place]])).key("people").expand(1)
```

`people` is an `Arc`, so giving it to the closure copies nothing. `ui.scroll_to_row("people", place)` brings one into view. A handler
can do the same without a message, with `scroll_to_row`, `bring_into_view` and `focus_key` from `guipui::component`. In `update` or
in a handler, they find what's only about to be shown too:

```rust
button(&theme, "Rename", Tone::Plain).on_press((naming.set(true), focus_key("name")))
```

**Text to copy from several places.** Labels aren't selectable until they're marked so, and `.selection_group()` on what holds
them has a chat, a log or a table selected and copied as one:

```rust
let line = |place: usize| {
    row()
        .child(text(format!("{place}")).width(40))
        .child(text(times[place].clone()).selectable())
        .child(text(lines[place].clone()).selectable())
};
list(lines.len(), 22, line).key("log").expand(1).selection_group()
```

The line numbers are left out of it, as they aren't `.selectable()`. What's side by side is copied with a tab between, so a
table goes into a spreadsheet as one, and rows that are scrolled out of sight are copied too.

**A dialog that checks.** What's being typed is a `Draft` in the application, and the dialog shows while there is one.
Each field is a `form_row`, which has its name over it and what's wrong under it:

```rust
let shown = |problem: Option<&'static str>| problem.filter(|_| draft.tried);
form_row(&THEME, "Email", email, shown(draft.email_problem()))
```

Trying to add marks it as tried and, with something wrong, moves the focus there with `ui.focus_key("email")`. So nobody is
told off for a field they haven't got to.

**Testing it.** With the `testing` feature of `guipui-window`, a [`Bench`](https://guipui.com/docs/guipui_window/bench/struct.Bench.html) runs the whole application as its window would, and
keeps what it asks of that window:

```rust
let mut bench = Bench::new(Size::new(480.0, 640.0), |handle, _window| App::new(path, handle));
bench.wait_until(|app| app.status == Status::Saved);
bench.act(|ui| ui.activate_role(Role::Button, "Add…"));
bench.act(|ui| ui.type_text("Ada"));
assert!(bench.close(Closing::Window));
```

`act` gives the application the messages that come of what's done. `bench.requests()` is what it has asked of its window, such as a new
title. Work on other threads may be done before the next line or not, so wait for it, and don't check what shows meanwhile.

- **A dialog for files** doesn't open in a test. `bench.dialog()` is what was asked, and `bench.choose(["notes.txt"])` answers it.
- **Its size:** `bench.ui.resize(size)`, then `bench.settle()`.
- **Other windows** are in `bench.windows()`. `bench.act_in("settings", |ui| ..)` does something in one, and `bench.close_window(..)`
  is the user closing it.
- **The application itself:** `bench.app()` to look at it, and `bench.app_mut()` to change it.
- **A drag a step at a time:** `bench.act(|ui| ui.handle(Event::PointerDown { pointer, position, kind }))`, then `PointerMove`, and `PointerUp` or
  `PointerCancel`, with whatever should happen in between.
- **The pointer:** `bench.act(|ui| ui.hover(point))` moves it without a press, and `ui.hover_key("name")` to something with a key.
  `ui.drag(from, to, 8)` drags a finger there over 8 frames, and `ui.drag_mouse` a mouse.
- **A phone's clock and bar:** [mobile.md](mobile.md#trying-it-in-a-test) says how to have them there.
- **How it's laid out:** `assert_eq!(bench.review_at([small, large]), [])` looks over the whole page at each size. [What it finds](#looking-over-a-page) is
  below.
- **A scene**, and whatever else the GPU draws, is empty in a picture until `bench.draw(seconds)` has drawn it. [Making a game](#making-a-game) has more. Only
  `bench.run(seconds)` moves what's animated in the interface.
- **Two clicks in one place** are a double press, as no time goes by between them: `bench.run(1.0)` in between makes them two.
- **Copying and pasting** needs `bench.ui.set_platform(MemoryClipboard::default())`.
- **Letters** are all taken to be as wide as each other, so that a test comes out the same on every computer. `Bench::with_fonts` has the
  window's own instead, for pictures: `bench.picture(2.0).save_png("page.png")`. Without a `Bench`,
  `Window::load_fonts` gives them.

`Handle::apart()` is less: a `Handle` with no window, and what's sent through it.

### Looking over a page

```rust
let problems = bench.review_at([Size::new(390.0, 800.0), Size::new(1280.0, 800.0)]);
assert_eq!(problems, []);
```

Each `Problem` has a `flaw`, and puts itself in words: `at 390×800, button "Save" (key "save") is cut off by 65 across, 150×34 at 305, 278`.

| `Flaw` | |
| --- | --- |
| `Unseen`, `Cut` | It can't be seen, or not all of it, however it's scrolled |
| `SticksOut` | It goes past the edge of the painted box it's in |
| `Squeezed` | Its words need more room than it has. Those with `truncate` don't |
| `Overlaps`, `Covered` | It's partly where something else is, or something else takes its presses |
| `Nameless` | It can be used, and a screen reader has nothing to call it |
| `Missing` | It's there at another of the sizes |
| `Restless` | The page goes on changing by itself |

- **It looks at what's open now.** Go to each page, and open each dialog, and review it there.
- **Something meant to be so** is left out with its key or its flaw: `problems.retain(|problem| problem.flaw != Flaw::Missing)`, as for a
  sidebar that's put away on a phone.
- **What's moving** isn't looked at while it's out of its place, so `bench.run(1.0)` first.
- **What must show at once** is another question: `assert!(bench.ui.in_view("save"))`. What can be scrolled to isn't a problem to `review`.
- **Real letters** are often narrower than a test's. `Bench::with_fonts` has the window's own.

**Testing a real page.** What's there for screen readers is in the page as elements, each with its role and name, over what they
stand for. So Playwright and other tools for browsers find a button by its name, though it's all drawn in one canvas:

```js
await page.getByRole("button", { name: "Add" }).dispatchEvent("click");
```

A plain `click()` waits for good, as the canvas is what's under the pointer. To press as a finger would, use the middle of the element's
`boundingBox()` with `page.mouse`.

## Where things are

| For | `use` |
| --- | --- |
| `column`, `row`, `text`, `input`, `list`, `uneven_list`, `tile_list`, `grid`, `scroll`, `painted`, `strokes`, `panel` | `guipui::element` |
| `button`, `field`, `text_area`, `checkbox`, `slider`, `stepped_slider`, `tabs`, `form_row`, `card` | `guipui_widgets::controls` |
| `radio`, `segmented`, `stepper` | `guipui_widgets::choice` |
| `number_field` | `guipui_widgets::number_field` |
| `History`, `Change` | `guipui::history` |
| `badge`, `count_badge`, `avatar` | `guipui_widgets::badge` |
| `progress_bar`, `progress_ring`, `spinner`, `level_meter` | `guipui_widgets::progress` |
| `Icon`, `icon` | `guipui_widgets::icons` |
| `toasts`, `banner`, `color_picker` | `guipui_widgets::toast`, `guipui_widgets::color_picker` |
| `markdown` | `guipui_widgets::markdown`, with the `markdown` feature |
| `dialog` | `guipui_widgets::dialog` |
| `drawer` | `guipui_widgets::drawer` |
| `bars`, `safe_area`, `safe_edges` | `guipui_widgets::bars`, `guipui_widgets::safe_area` |
| `changing`, `pages`, `fade_edges` | `guipui_widgets::changing`, `guipui_widgets::pages`, `guipui_widgets::fade` |
| `menu`, `popup` | `guipui_widgets::menu` |
| `select`, `combo`, `date_picker`, `menu_button`, `reorder`, `table`, `tree`, `dock`, `palette`, `line_chart`, `plane`, `scrollbar` | `guipui_widgets::select` and so on, each with its own name |
| `Theme`, `Tint`, `theme(cx)` | `guipui_widgets::theme` |
| `Point`, `Size`, `Rect`, `Insets`, `Axis`, `Edge` | `guipui::geometry` |
| `Length`, `Align`, `Justify`, `Float`, `TextAlign` | `guipui::style` |
| `Color`, `Paint`, `Transform`, `BlurMaterial` | `guipui::paint` |
| `canvas`, `svg`, `image`, `picture`, `native` | `guipui::element` |
| `Canvas`, `Painter`, `Path` | `guipui::paint::canvas` |
| `Pixmap`, `ImageId` | `guipui::paint::image` |
| `Picture`, `Panel`, `Projection` | `guipui::paint::picture`, `guipui::paint::panel`, `guipui::paint::projection` |
| `Stroke` | `guipui::paint::stroke` |
| `Animated`, `Steps`, `Feel`, `Curve` | `guipui::animation` |
| `Cx`, `component`, `Callback`, `Function` | `guipui::component` |
| `Key`, `Shortcut`, `Event`, `PointerEvent`, `PointerPhase`, `Pinch`, `ItemOver`, `FilesOver`, `CellEvent`, `ScrollEvent` | `guipui::event` |
| `Command`, `Reply` | `guipui::command` |
| `Keymap` | `guipui::keymap` |
| `Menu` | `guipui::menu` |
| `Role` | `guipui::access` |
| `File` | `guipui::file` |
| `Cursor`, `Preferences` | `guipui::platform` |
| `#[component]`, `rsx!` | `guipui_macros` |
| `run_app`, `App`, `Handle` | `guipui_window::app` |
| `Window`, `run`, `Request` | `guipui_window` |
| `Bench` | `guipui_window::bench`, with the `testing` feature |
| `Problem`, `Flaw` | `guipui::ui::review`, with the `testing` feature |
| `Store` | `guipui_window::store` |
| `Buzz`, `Showing`, `Frames`, `RawInput` | `guipui_window` |
| `Input`, `Control`, `By`, `Moves`, and `Pace` for a game | `guipui_window::held` |
| `RawKey`, `RawButton`, `RawTouch` | `guipui_window` |
| `Live`, `run_live`, `live`, `Running` | `guipui_2d::live`, with the `live` feature |
| `Frame`, `Draw` | `guipui_2d::frame` |
| `Sheet`, `Cell`, `Frames` for a game, `sprite` | `guipui_2d::sheet` |
| `circle`, `rect`, `line`, `polygon`, `area` | `guipui_2d::shape` |
| `Camera` for a game, `Kept`, `Paper`, `Material` | `guipui_2d::camera`, `guipui_2d::kept`, `guipui_2d::paper`, `guipui_2d::material` |
| `Scene` for a game, `scene`, `drawn`, `icon` | `guipui_2d::scene` |
| `Sounds`, `Clip`, `Manner` | `guipui_sound` |
| `Draws`, `Gpu`, `Place`, `FORMAT`, `drawn_by`, `raw` | `guipui_wgpu::draws` |
| `Stage`, `View` | `guipui_model::stage` |
| `Player` | `guipui_model::player` |
| `Scene`, `Placed`, `Camera`, `Lens` | `guipui_model::scene` |
| `Sun`, `Sky`, `Lamp`, `Fog`, `Shadows`, `Reach` | `guipui_model::light` |
| `Mesh`, `Corner`, `Surface` | `guipui_model::mesh` |
| `Model`, `Cover`, `Pose` | `guipui_model::model`, `guipui_model::cover`, `guipui_model::pose` |

Every field and method is in [the reference for the code](https://guipui.com/docs/guipui), and `cargo doc --open` in your project makes the same
for the version it uses.

Some things that are easy to trip over:

- Text doesn't take its size from what it's in, though it does take its colour. Give each its `font_size`, as with
  `theme.text_size` beside the ready-made controls.
- What's pressed has the focus once the button is let go over it. For a press that begins a drag, call `ui.focus_key` as it
  goes down.
- A look while the pointer is over something, or it's pressed, is a change to its `Paint`:
  `.pressed(|paint| Paint { background: Some(theme.accent), ..paint })`, and `.hovered(..)` the same.
- `on_key` isn't told what's held along with a key, and `on_press` isn't either. `ui.modifiers()` says, in `update`.
- A `scroll` in a plain `column` is as tall as what's in it, and so never scrolls. Give that `column` `.expand(1)`, and whatever it's
  in. [Sizes and places](#sizes-and-places) has more.
- The nearest element to the pointer that does anything has a press, and what's around it isn't told. That's so even if it only
  shows a hint of its own or can be selected. [Who hears what](#who-hears-what) has the rest.
- A colour that's partly clear looks heavier on a dark background than on a light one, as colours are mixed as light is. A wash
  of 0.14 that's faint on white takes about 0.05 on dark blue.

[The kitchen sink](../examples/kitchen-sink) has a "How do I..." table, and the code of everything it shows. There are
applications of a single file too: `cargo run -p guipui-window --example counter`, and `clock`, which hears from another
thread.

## Sizes and places

A `column` puts what's in it one under another, and a `row` side by side. Along that line, and only there:

| | |
| --- | --- |
| nothing | As big as what's in it. With too little room it's made smaller, though not so small that what's in it doesn't fit. |
| `.expand(1)` | A share of the room that's left once the rest have had theirs, however big what's in it is. Two with the same number come out the same size, and one with 2 is twice as big. |
| `.width(200)` in a `row`, or `.height(..)` in a `column` | That big, but made smaller all the same with too little room. |
| `.shrink(0)` | Never made smaller, whether its size was set or not. Buttons and tabs have this already. |

`Length::Fill(1.0)` as a width or height is the same as `.expand(1)` along the line. Across it, it takes all there is. `.fill()` is that both
ways, so it does for the outermost element, and wherever you'd rather not think about which way the line goes.

Across the line, a child is as wide as its `column` or as tall as its `row`, unless it has a size, or `align` says otherwise.

- `.align(..)` places what's inside across the line, and `.justify(..)` along it. `.center_content()` is both.
- `.align_x(..)`, `.align_y(..)` and `.center_self()` place this one in what holds it. Along the line there may be nowhere to
  go: put `row().expand(1)` before something to push it to the far end.
- For something that scrolls to have the rest of a window, everything it's in, from the root down, has to have a height or
  `.expand(1)`. One that's left out is as tall as what's in it, and then nothing inside it needs to scroll.
- `.put_away(true)` leaves a child out and keeps its state, as for a tab behind another. Its timers go on.
- `.absolute()` takes a child out of the line, and places it against the whole box of its parent, over the padding. It starts
  at the top left. `.align_x(Align::End)` and `.align_y(Align::End)` take it to the other sides, and margins move it from there:

```rust
stack().child(picture).child(badge.absolute().align_x(Align::End).margin(Insets { right: 6.0, top: 6.0, ..Insets::ZERO }))
```

- `.outline(2, color)` draws a line round the outside, which takes no room, so what's selected doesn't push the rest about. A
  `border` does take room.
- `ui.measure()` measures text before it's shown, as for a column as wide as its longest name. Its `width` is exact, for letters
  that have to line up with something else.
- Text wraps when there's too little room. `.truncate()` keeps it to one line ending in dots, and `.no_wrap()` to one line that's cut
  off, as for code. `.even_digits()` has numbers line up.
- `.on_layout(|rect| ..)` tells where something is, once it's been laid out. So what depends on it is a frame late. For what depends on
  the window's size, `App::resized` is told before the first frame, and a component can ask `cx.screen()`.

## Who hears what

| | |
| --- | --- |
| A press, `on_press`, `on_pointer` | The nearest element under the pointer that does anything, and no other. One that's only a `list` or a `scroll` leaves a mouse's press to what's around it. |
| The rest of a drag | The element it began on, wherever the pointer goes, until it's let go of. |
| The wheel, `on_scroll` | The nearest first, then outward. One that returns `None` leaves it to the next. What scrolls takes the way that it scrolls, and what's around it hears of the other. A wheel turned with Shift held goes sideways. |
| `on_hover`, `on_focus` | Every element the pointer or the focus is inside. `on_own_focus` is only for the one that has it. |
| Something dragged, `on_item_drop` | The nearest that takes items, then outward. One that returns `None` leaves it to the next. |
| Keys, `on_key` | What has the focus, then outward, then shortcuts and commands. |
| Arrows, `on_nav` | What has the focus, then outward until one returns `Some`. With none, the focus moves. A controller's are the same. |
| A menu, `on_context` | The nearest with one, by a right click, a finger held still, a keyboard's menu key or Shift and F10, a controller's button, or a screen reader. On what can be dragged by a finger, it opens as the finger lifts. Text to select or type in has its own instead, and what `on_pointer` follows has none by finger. |

An element that only shows something is looked through by presses, and one with a background is too unless something in it takes them.
`.blocks_pointer(true)` stops them.

What you put on a component, as in `plane(props).on_layout(..)`, joins what it does itself. `on_layout`, `on_scrolled`, `on_hover` and
`on_focus` are told to both. `on_scroll`, `on_key`, `on_nav` and `on_context` go to yours first, and to its own if yours returns `None`.
Any other of yours takes the place of its own, so an `on_pointer` on a `plane` is no longer moved by dragging. Shortcuts of yours come
before its own, but its own come before the commands of a menu: put Cmd and 0 on a `plane` with `.shortcut(..)` for it to do something of yours.

A `PointerEvent` has `position` in the window, and `local` from the element's own corner, whose `size` it gives as well.

## Lists

| | |
| --- | --- |
| `list(count, height, row)` | Every row is as tall as the others. Any number of them. |
| `uneven_list(count, guess, row)` | Each is as tall as what's in it. |
| `tile_list(count, least_width, height, tile)` | As many across as fit, each at least so wide. |
| `grid(rows, columns, cell)` | Scrolls both ways, with headings held in place. `Tracks::sized` gives each row or column a size of its own, and `Tracks::led` only the first few. |
| `table(props)` | A `grid` with the rest done: headings that sort and are dragged, selecting, copying and editing. |

Use `list` unless rows differ in height, `grid` for cells of your own or to hold the first columns still, with `.pin(rows, columns)`, as for line
numbers beside code that scrolls sideways, and `table` for figures and records. `list`, `grid` and `table` stay exact however many
millions of rows there are. An `uneven_list` keeps a height for every row, so it's for thousands more than millions.

All of them make only what's near the view, so they need a height, or `.expand(1)` in something that has one. Margins on a row
are ignored: use padding.

A chat or a log is an `uneven_list` that begins at its end and stays there, unless the user has scrolled up to read:

```rust
uneven_list(messages.len(), 60, move |place| bubble(&messages[place]).key(messages[place].id.to_string()))
    .key("messages")
    .sticks_to_end()
    .expand(1)
```

The keys are how it holds still while older messages are put in above what's being read. `ui.scroll_to_row("messages", place)`,
`ui.scroll_to_end("messages")` and `ui.scroll_to("messages", offset)` move it. Until a row has been seen it counts as `guess` tall, so
the scrollbar settles as it goes. `ui.scroll_to_cell("table", row, column)` does it for a `grid`, and
`scroll_to_axis` and `scroll_of_axis` are for how far one is scrolled sideways, as `scroll_to` and `scroll_of` are only up and down there.

`.on_cells(|event| ..)` on a `list` or `grid` hears a press on a row or cell and each that it's dragged on to, for selecting them.
It counts the rows and columns that are held still, and its `inside` is false where there are no cells, as under a short table.
A button or a field in a cell keeps its own presses. `.headings(1)` holds the first row still, and both `on_cells` and `scroll_to_row` count
from the one after it.
`.selection_group()` has its words selected as one, and `.selection_column(1)` on some of them keeps a selection to those.
`.on_scrolled(|info| ..)` hears each time something has scrolled, as for marks beside it, or for getting more as its end comes near.
For something that scrolls in a way of its own, `scrollbar` is one to put beside it.

A `table` is given its columns, how many rows, and what a cell says:

```rust
let cells = Cells::of(files.clone(), |files, row, column| files[row].say(column));
let columns = vec![Column::new("Name", 220.0), Column::new("Size", 90.0).numeric()];
table(TableProps {
    selects: Selects::Rows,
    on_sort: Callback::new(Msg::Sort),
    sorted: Some((1, Order::Descending)),
    ..TableProps::new("files", columns, files.len(), cells)
})
```

It sorts nothing itself: `on_sort` asks you to, with a pair of the column's place and an `Order`. What `Cells::of` is given has to be `PartialEq`, as the
table is only made again when it changes. Rows are counted without the headings, also by `ui.scroll_to_row("files", 50)`. A cell's key is
`files-cell-50-Size`, with the key of its row if there's a `row_key`, and of its column. `props.cell_key(cell)` makes one. `ui.scroll_of("files")` says
what part of it is in view. With a `row_key`, what's selected goes with its row as the rows are sorted.

A table that's large and changes often is best given a handle to its data that's equal while a revision is, so that comparing it costs nothing.
`cell_style` gives a cell's words another colour or weight, and `own_cell` shows something else there.

To edit a cell, have `own_cell` give a field for the one that's `editing`, and give the focus back to the cell with `focus_key` as it ends.
`on_open` hears a double press and F2, and Enter where there's no `on_pick`. `on_type` hears what's typed on a cell, to begin a field with.

While a cell has the focus, the table takes the arrows, Page Up and Down, Home and End, and Command or Control with an arrow, Home or End, all of
them with Shift to select more, and Command or Control with A and C. The rest, such as Delete and pasting, is for `.on_key(..)` and
`.shortcut(..)` on the table.
`on_move_column` gets a `Moved`, and `moved.apply(&mut columns)` does it.

## Drag things about

`.drag_item(name)` lets an element be dragged, and `.on_item_drop(..)` takes what's dropped. The name says what it is, and is yours
to choose:

```rust
row()
    .key(card.id.to_string())
    .drag_item(card.id.to_string())
    .on_item_over(move |over: Option<&ItemOver>| Msg::Over(over.map(|over| (place, over.along(Axis::Vertical) > 0.5))))
    .on_item_drop(move |over: &ItemOver| Msg::Drop(over.item.clone(), place))
```

- `along` is how far along the element the pointer is, from 0 to 1: before the middle is before this card, and after it is after.
- The nearest element around the pointer that takes items has it. So a card can say where among the others, and the column
  behind them, which takes items too, is for the space under the last.
- A mouse picks one up at once, and a finger after resting on it. Near the end of something that scrolls, that scrolls.
- What's dragged is lifted a little, follows the pointer and swings as it's carried, and stays in its place, faint, until it's dropped.
  Escape puts it back. One that nothing takes goes back by itself.
- `.on_item_lifted(|lifted| ..)` beside `.drag_item(..)` hears true as it's picked up and false as it's let go of. It's for showing what
  takes it only meanwhile, such as somewhere to throw it away.
- `.on_item_let_go(|end| ..)` beside `.drag_item(..)` hears where it was let go of, and whether something took it, for taking a thing away by
  dragging it out. Return a message and it doesn't fly back to its place.
- Going from one element to another, the first hears `None` and then the next hears where it is. So one "where it would land" in the
  application is always right.
- The same element can be pressed, and can have others in it that are dragged by themselves. Its list may scroll it out of view
  meanwhile. Near the edge of something that scrolls, that scrolls, faster further out and the longer it's held. Where lists are side by
  side in something that scrolls too, both do. `Options::fastest_pull` says how fast it gets.
- A keyboard can't drag. Give another way to do the same, such as a menu, or keys that move what has the focus.

`tree` in `guipui-widgets` has this built in: with `on_move` its branches are dragged into and between each other, and gives a
`BranchMoved` that `apply` does to your branches.

For rows to put in order, `reorder` does all of this, with a line where the row would land, and Alt with the arrows, Home and End:

```rust
let row = Function::with(chores.clone(), |chores, place| chore(&chores[place]));
reorder(ReorderProps::new("today", keys, row, Callback::new(Msg::Moved)))
```

`Msg::Moved` gets a `Moved`, and `moved.apply(&mut chores)` moves it. It makes every row, unless its `heights` are `Heights::Each(30.0)`,
or `Heights::About(30.0)` for rows that differ: then it makes those in view.

Lists with the same `group` take rows from each other by dragging, though not with the keys. Then `from_list` says which one it came from,
and where rows can come or go while one is dragged, find it there by its `key`. Any other items dragged over it are left to what's around it.

In a test, a row's key is the list's name and its own, as in `today-sweep`:
`ui.focus_key("today-sweep")`, a `ui.tick(0.02)`, and `ui.press_shortcut(&Shortcut::new(Key::Down).alt())` moves it down.

`.on_pinch(|pinch| ..)` hears two fingers on a screen or a Mac's trackpad, and a wheel turned with Control held, for zooming. `by` is
how many times bigger, and `position` what should stay where it is.

## Keep a big view quick

The interface is built again after each message, which costs little until there are thousands of elements. A thousand
checkboxes in a `scroll` take a few milliseconds each time. Use `list` for long lists, as it only makes the rows in view.
If something else is big, make it a component: while its props are the same it isn't built again. Shift and F12 shows
where the time goes.

## Pictures

Anything that makes a picture can be shown anywhere a picture can: in the page, on a sprite, or on a model.

| For | Make |
| --- | --- |
| A picture from a file, or a drawing that's added to, saved or looked through | A [`Canvas`](#draw-something-of-your-own), which the processor draws |
| Sprites and shapes that move | A 2D `Scene` [that you keep](#a-scene-in-a-page), or `guipui_2d::scene::picture(deps, draw)` |
| Trails, and what's drawn all over in every frame | A [`Paper`](#pictures-that-change) |
| A model | [`guipui_model::element::picture(&model, clip, view)`](#3d-models) |
| A 3D world, or wgpu of your own | `guipui_wgpu::draws::picture(it)`, with an `it` that's [`Draws`](#draw-on-the-gpu) |
| Buttons, fields and lists to use there | A [`Panel`](#panels) |

Here `painting` is any of them. What `picture` gives is a `Picture`, and a reference to any of the rest becomes one:

```rust
element::picture(&painting).size(320, 200) // in the page

let sheet = Sheet::shown(&painting, 320, 200);
frame.draw(sprite(&sheet.whole(), (160.0, 100.0))); // on a sprite

let cover = Arc::new(Cover::shown(&painting, 320, 200));
Mesh::default().face(&corners, Color::WHITE).pictured(&cover) // on a model
```

- 320 and 200 are how many pixels it's drawn with there. A `Canvas`, a `Paper`, a `Panel` and a `Picture` that's `.sized(..)` have a size of their own,
  which goes before that, and are drawn once however many show them. In the page, one without needs a size, or `.fill()`.
- Make each once and keep it, the `Sheet` and the `Cover` too.
- Whatever shows one is drawn again as it changes. Drawing in one asks for no frame by itself, so send a message after it if nothing else does.
- All but a `Canvas` need a GPU. Without one, and in Bevy, they're left out.
- A scene can be shown within itself. There it's as it last was.

## Draw something of your own

`painted(deps, paint)` shows whatever `paint` draws, at the pixels it's shown at. A `Path` is an outline of any shape:

```rust
fn paint(painter: &mut Painter, filled: &bool) {
    let mut path = Path::new();
    path.move_to(Point::new(4.0, 30.0));
    path.curve_to(Point::new(4.0, 4.0), Point::new(36.0, 4.0), Point::new(36.0, 30.0));
    path.close();
    if *filled {
        painter.fill(&path, Color::WHITE);
    }
    painter.stroke(&path, 2.0, Color::WHITE);
}

painted(filled, paint).size(40, 40).on_press(Msg::Toggle).role(Role::Switch).label("Dome").checked(filled)
```

`paint` can't capture anything: what it shows comes through `deps`. A `Painter` draws no text. Put `text` over the picture,
as further children of a `stack`. A picture says nothing to a screen reader, so give it a
role and a label; [accessibility.md](accessibility.md) has a checklist.

It's drawn again only as `deps` or its size changes, so give each part that changes by itself its own.

A picture in a file is shown with a `Canvas`. Make it once and keep it, as a copy of it is the same one:

```rust
fn picture(bytes: &[u8]) -> io::Result<Canvas> {
    Ok(Canvas::from(Pixmap::decode(bytes)?))
}

let logo = picture(include_bytes!("logo.png"))?;
canvas(&logo).size(40, 40).label("Our logo")
```

`Canvas::new(512, 512)` is an empty one. `it.draw(|painter| ..)` draws over what's there, and `it.pixmap()` is what it has, to save or look through.

`Pixmap::decode` reads PNG files. Turn on the `pictures` feature of `guipui` or `guipui-window` for JPEG, WebP and the first frame of a GIF, also in
assets. A photo is turned the right way up. Colour profiles are ignored, so a photo with a wide one looks a little dull.

It's stretched to the size it's given. For an SVG, `svg(..)` stays sharp at any. `image(id, size)` is for a texture that a Bevy game or a host of your
own has.

`strokes` is for lines and curves that move, such as wires between things. The GPU draws them, so they cost much less and stay
sharp as they're zoomed into:

```rust
let mut path = Path::new();
path.move_to(from);
path.curve_to(from + bend, to - bend, to);
strokes([Stroke::new(&path, 2.0, theme.accent)])
```

They're placed from the element's corner, and may go past its edges. `Path::through(&points)` is a smooth line through points, and
`stroke.distance(point)` says how near a press was.

`line_chart(LineChartProps::new("load", "Processor", vec![Line::new("Core 1", points)]))` draws a chart, with its axes, the values
under the pointer, gaps where a value is `NaN`, and a table of the same for whoever would rather read it. `height` is of the chart itself:
the names of several lines go above that, and what's along the bottom under it. `up_marks` says which values have a line across,
and `across_marks` what's named along the bottom, with `up_words` and `across_words` to put them in words.

`plane` is a surface to move about and zoom, for a board or a map. It's given a rectangle for each thing on it and a function
that shows one, and makes only those in view. `under` and `over` are for what's drawn behind and in front, such as `strokes`:

```rust
let areas: Arc<[Rect]> = cards.iter().map(|card| card.area).collect();
let item = Function::with(cards.clone(), |cards, place: usize| text(cards[place].title.clone()));
let wires = Function::with(wires.clone(), |wires, _in_view: Rect| strokes(wires.iter().cloned()));
plane(PlaneProps { under: Some(wires), overview: true, ..PlaneProps::new("board", areas, item) }).label("Board")
```

Things on it are laid out at one size and shown at another, so a border of 1 is thinner than a pixel when it's zoomed far out. For one that
has to be seen, keep the `view` yourself, with `on_view`, and make its width `1.0 / view.zoom`. That makes every card again as the zoom
changes, so go in steps, such as powers of 2.

### What costs most

For 400 of each in view, with a frame's work on the processor and the graphics chip of an M-series Mac together:

| | Milliseconds a frame |
| --- | --- |
| Plain boxes, `.radius(8)` or not | 2 |
| The same with a `soft_shadow` | 2 |
| `.clip()` with square corners | 2 |
| `strokes`, a new curve in each every frame | 8 |
| `painted`, still | 3 |
| `painted`, a new picture in each every frame | 27 |
| `.radius(8).clip()` cutting something at the corners | 31 |
| `.opacity(0.5)` on more than one thing at once | 30 |

A frame has 16 ms, or 8 on a fast screen. So on hundreds of small things leave out rounded clips and `opacity`. Only what's in it reaching the
corners makes `.clip()` cost this: a card with rounded corners and padding costs nothing more, and neither do pictures cut to theirs.
A colour with `with_alpha` fades one thing for nothing.

For [pictures](#pictures), the processor's part alone, on an M2 Ultra at 1920 by 1080:

| | Milliseconds a frame |
| --- | --- |
| 100 scenes, still | 0.23 |
| The same, with one that moves | 0.28 |
| A world of 400 models, drawn in every frame | 0.17 |
| A `Canvas` of 1024 by 1024, still | 0.05 |
| The same, with a stroke on it in every frame | 0.06 |
| With twenty lines right across it | 0.55 |
| With all of it cleared | 0.93 |
| A `Paper` of 1024 by 1024, with a stroke on it in every frame | 0.13 |

A `Canvas` costs by how much of it is drawn on, so it's as good as a `Paper` for a pen, and worse for what covers it in every frame.

## Draw on the GPU

Sprites, circles, lines and the like are ready made: see [Making a game](#making-a-game), which is for a page's own drawings too. This is for
wgpu itself.

An element can bring what draws it:

```rust
fn shade(level: &f32, gpu: &Gpu, place: &Place) -> bool {
    let pipelines = gpu.shared(|device, _queue| Pipelines::new(device));
    pipelines.draw(gpu, place.target, *level);
    false
}

guipui_wgpu::draws::raw(0.5, shade).height(80)
```

- `place` has the `target`, of the format `draws::FORMAT` and with alpha multiplied into its colours, with its `width` and `height` in pixels, the `scale` of the screen, and the `time` for what goes
  round and round. What's drawn is kept, and `shade` is called again only when the value it's given isn't equal to the last, or its size changes.
- Returning true draws it again in the next frame, for something moving.
- `gpu.shared(make)` is for what's made once for all such elements: pipelines, buffers, a `Stage`. It's
  kept by its type, so give it one of your own: a struct round the `Stage`, as another library may keep a `Stage` too.
- Without a GPU, what's behind it in a `stack` shows.

What changes by itself, or takes more than a few lines, is a type of yours that's `Draws`:

```rust
#[derive(Clone)]
struct Map(Arc<Mutex<Tiles>>);

impl PartialEq for Map {
    fn eq(&self, other: &Map) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Draws for Map {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let tiles = self.0.lock().unwrap();
        // Draw them into place.target.
        false
    }

    fn drawn_from(&self) -> u64 {
        self.0.lock().unwrap().changes
    }
}

// In `view`:
drawn_by(self.map.clone()).height(300)
```

- `drawn_from` is asked in each frame of the window, and `draw` is called once it says something else. That alone asks for no frame: have a
  message sent, as from another thread with a `Handle`. Or leave it out, keep `draws::picture(map)`, which is a
  [picture](#pictures), and call its `changed()`.
- One shown at two sizes is drawn twice in a frame. So move things on [in `App::frame`](#in-3d), and only draw here.
- `sharpness` draws an element with fewer pixels than the screen has, for a phone.
- `gpu.picture(&picture, (320, 200), place)` is another picture as a texture, drawn first if it has to be. Ask before borrowing from `gpu.shared`.
- `on_pointer` follows drags over it, with a `phase` of `Down`, `Move` or `Up`. An `Up` is `cancelled` when a call or a swipe from the screen's edge took the finger away, so don't throw or drop anything then.
  Besides that, `on_button` drags with another button, `on_scroll` takes the wheel for zooming, and `on_move` says where the pointer is. Put them on a
  `stack` holding it, with labels as further children over it.
- Depend on `wgpu = "27"`, the major version that `guipui-window` does.
- In a test, [`bench.draw`](#making-a-game) draws it.

### 3D models

`guipui-model` shows a model from a `.glb` file, with a light, a shadow on the ground and its animations. Here is one by itself, playing its
first clip over and over:

```rust
// Kept in an `Arc`, and made once: Arc::new(Model::read(include_bytes!("dragon.glb"))?)
guipui_model::element::model(&self.dragon, Some(0), View::default()).size(200, 200)
```

To go from one clip to another, have a `Player` and a `Draws` [of your own](#draw-on-the-gpu):

```rust
let model = Model::read(include_bytes!("dragon.glb"))?;
let mut player = Player::default();
player.play(model.find("idle").ok_or("it has no idle clip")?);

// In `App::frame`:
player.advance(seconds, &model);

// In `Draws::draw`:
View::default().draw(gpu, place, &model, &player.pose(&model));
```

- `play` loops a clip and `play_once` goes back to the last loop after it. Each eases into the next.
- Parts moved as a whole and skins held by several bones both work, up to 240 bones, in a browser too.
- `View` turns, tilts and zooms, and has the colour behind.
- Materials give their colour, metal, roughness, glow and clear coat. A clip can morph a shape as well. Pictures on a file's surfaces
  aren't read, which the log says, only those given to a `Mesh`. A `Mesh` has one picture.

A game has many at once. A `Scene` draws any number, each in a place and pose of its own, seen from wherever its `Camera` is:

```rust
let (low, high) = (Vec3::new(-20.0, -1.0, -20.0), Vec3::new(20.0, -0.01, 20.0));
let field = Model::from(Mesh::default().block(low, high, Color::srgb(0.3, 0.5, 0.3)));
let poses: Vec<Pose> = goblins.iter().map(|goblin| goblin.player.pose(&model)).collect();

let mut models = vec![Placed::new(&field, field.rest()).shadowless()];
for (goblin, pose) in goblins.iter().zip(&poses) {
    models.push(Placed::new(&model, pose).at(goblin.place).turned(goblin.angle).tinted(goblin.color));
}
let camera = Camera::new(Vec3::new(0.0, 12.0, 16.0), Vec3::ZERO);
Scene::new(camera, &models).draw(gpu, place);
```

- Places are `Vec3`s of `glam`, so depend on `glam = "0.30.10"`: another version's are other types.
- `Camera::new` sees 0.8 radians from top to bottom, from 0.1 away to 500. Set its `lens`, `near` and `far` for others.
- `.turned(angle)` is round its height. Set `turn` to a `Quat` for any other way, as from an engine for physics.
- Keep the models. One that's read again, or made of a `Mesh` again, is sent to the GPU again.
- All of the same model are drawn together, so hundreds cost little more than one.
- A `Mesh` makes a model in code, of blocks, balls, pillars, cones, faces and anything `spun` from an outline. `smoothed` rounds off how
  its edges look. A `Surface` in place of a colour can glow or be metal.
- `Lens::Flat` sees everything the same size however far it is, as many games of building and tactics do. `Lens::Board` does too, and
  keeps the squares of a board square when it's seen from a slant.
- `camera.on_ground(..)` is where on the ground a point of the picture is, for placing things with the pointer.
  `camera.on_screen(..)` is where in the picture a place is, for a label over someone's head.
- A tint that's see-through fades a model. `.washed(..)` turns it towards a colour, as white for a moment when it's hit, and
  `.glowing(..)` makes it give off more or less light.
- `draw` has one `Stage` for the whole window. Keep [one of your own](#draw-on-the-gpu) for anything further. Its `draw_among` is
  `draw_scene` with things of your own under the models and over them, as rings on the ground or sparks.
  `camera.matrix(..)` puts them in the same places. For a pass of your own, call `prepare` and then `paint` in it.
- Over a see-through `background`, what's behind the element shows.

**Light.** A `Scene` is lit by its `sun`, its `sky` and any `lamps`, and what's far fades into its `fog`:

```rust
let lamps = [Lamp { place: Vec3::new(4.0, 3.0, 0.0), color: Color::srgb(1.0, 0.8, 0.5), ..Lamp::default() }];
let scene = Scene {
    sun: Sun { toward: Vec3::new(0.4, 0.8, 0.3), strength: 0.3, ..Sun::default() },
    fog: Some(Fog { color: sky, ..Fog::default() }),
    lamps: &lamps,
    shadows: Shadows::Everywhere(Reach::default()),
    ..Scene::new(camera, &models)
};
```

- Without a word the sun has a strength of 0.85, and the sky and a lamp one of 1. A lamp reaches 10, and fog goes from 40 away to 120. Shadows are `Everywhere` and reach 56 from the camera.
- In a `Reach`, shadows are seen as far as `far` from the camera, and are finest as far as `near`. For something small seen from
  far off, such as a board, set `near` to a little past its far side.
- `Shadows::Ground(height)` draws them on level ground only, which costs the least. Draw the ground itself a hair lower.
  `Shadows::Everywhere(..)` has them fall on everything, sharp near the camera and softer further off.
- Lamps cast no shadows. The 64 nearest what's seen are used, and the 16 nearest each model, so make large ground of several.
- `soft: 0.0` lights rounded things as real light would, for a world meant to look so.

**What's drawn.** A `Placed` can be `.shadowless()`, or `.fogless()` as the sky is. `.outlined(color)` draws a line round it, seen
through whatever hides it, and `.cut(height)` leaves out what's higher, to look into a house from above. `camera.facing()` turns
something flat towards the camera.

**Models of your own.** A `Surface` can be `unlit`, `see_through`, seen from `both_sides`, or one that `adds` its light to what's behind.
For land and the like, give a `Mesh` its corners, and a picture for its surface:

```rust
let picture = Arc::new(Cover::new(256, 256, pixels).cells(16).sharp());
let surface = Surface { rough: 1.0, ..Color::WHITE.into() };
let land = Model::from(Mesh::default().triangles(&corners, &indices, surface).pictured(&picture));
```

- A `spot` past 1 begins the picture again, so one of grass or boards can cover a field.
- `cells` says how large each of many pictures in one is, so that none runs into the next far away. `sharp` keeps the pixels of small
  pictures, and `bumps` gives a second picture of which way the surface leans, as a normal map does.
- A model can be read or made on any thread, as with `handle.work`, and those that share an `Arc<Cover>` send it once.

**Pictures that change.** A screen, an easel or a mirror wears a [picture](#pictures), and is kept up with it. A `face` with four
corners shows all of it:

```rust
let painting = Canvas::new(512, 512);
let corners = [Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 2.0, 0.0), Vec3::new(-1.0, 2.0, 0.0)];
let easel = Mesh::default().face(&corners, Color::WHITE).pictured(&Arc::new(Cover::shown(&painting, 512, 512)));
```

- A whole `Mesh` wears it. For a screen on a model that's read from a file, put a face where `model.place_of(..)` says the screen is.
- A screen gives off its own light, so make its `Surface` `unlit`. One that's partly clear needs `see_through`, and `.holed()` cuts it out where it's clear.
- From far away it's shown by smaller copies, which the GPU makes again each time it changes, while it's in view.
- `Scene::draw` sees to all this. With a `Stage` of your own, call `let worn = scene.worn(gpu, place)` before borrowing that, and then `stage.wear(worn)`.

**Parts.** `model.joint("Hat")` says where one is among a pose's `joints`, to be moved, sized or hidden in a pose. `model.only(..)` is a copy without some, and
`model.painted(&[("Shirt", color)])` one with a material in another colour.

**Speed.**

- Models of 60 triangles and more have simpler shapes made for them, which are used far away and for shadows. One with thin parts that
  would be lost, such as bars, is kept whole.
- A phone's GPU has more pixels to fill than a scene needs. Return `0.67` or so from `Draws::sharpness` there: the scene takes less than
  half the pixels, and words and buttons stay as sharp as ever. It's the first thing to try if a phone gets hot.
- Each way of drawing is made as it's first needed. `stage.make_ready()` makes them all, for a loading screen.
- `Stage::with_samples(.., 1)` leaves out the smoothing of edges, for a slow GPU.

The kitchen sink's 3D models page turns by dragging, and shares its state with what draws it through an `Arc`. Its 3D worlds page has
the hours, weather, lamps and shadows, and a picture of one model used in the interface.

A page of the web, a map or a camera is a view the phone, or the Mac, already has, and `native` gives it room:
[native.md](native.md#views-of-the-systems-own).

### Panels

A `Panel` is a part of the page that shows on something in a scene, as on the screen of a computer, and is used there:

```rust
use std::sync::Arc;

use glam::Vec3;
use guipui::element::{Element, panel, stack, text};
use guipui::paint::Color;
use guipui::paint::panel::Panel;
use guipui::ui::Ui;
use guipui_model::cover::Cover;
use guipui_model::mesh::{Mesh, Surface};
use guipui_model::model::Model;
use guipui_model::scene::{Camera, Placed, Scene};
use guipui_wgpu::draws::{Draws, Gpu, Place, drawn_by};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::Theme;
use guipui_window::app::{App, run_app};
use guipui_window::{RunError, Window};

const THEME: Theme = Theme::DARK;

#[derive(Clone)]
struct Room(Arc<Model>);

impl PartialEq for Room {
    fn eq(&self, other: &Room) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Draws for Room {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let computer = [Placed::new(&self.0, self.0.rest()).turned(0.5)];
        Scene::new(Camera::new(Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO), &computer).draw(gpu, place);
        false
    }
}

struct Lab {
    screen: Panel,
    room: Room,
    open: bool,
}

impl Lab {
    fn new() -> Lab {
        let screen = Panel::new(320, 240); // in the interface's units
        let corners = [(-1.6, -1.2), (1.6, -1.2), (1.6, 1.2), (-1.6, 1.2)].map(|(x, y)| Vec3::new(x, y, 0.0));
        let glass = Surface { unlit: true, ..Color::WHITE.into() };
        let cover = Arc::new(Cover::shown(&screen, 320, 240));
        let computer = Mesh::default().face(&corners, glass).pictured(&cover);
        Lab { screen, room: Room(Arc::new(computer.into())), open: false }
    }
}

impl App for Lab {
    type Message = ();

    fn view(&self) -> Element<()> {
        let said = if self.open { "The door is open" } else { "The door is shut" };
        let controls = panel(&self.screen)
            .pad(24)
            .gap(12)
            .background(THEME.background)
            .child(text(said).color(THEME.text))
            .child(button(&THEME, "Door", Tone::Primary).key("door").on_press(()));
        stack().fill().child(drawn_by(self.room.clone())).child(controls)
    }

    fn update(&mut self, _message: (), _ui: &mut Ui<()>) {
        self.open = !self.open;
    }
}

fn main() -> Result<(), RunError> {
    run_app(Window::default(), |_handle, _window| Lab::new())
}
```

- **It's a part of the page**, with its messages, state, theme, commands and shortcuts. It takes no room where it's written.
- **It's laid out in its own size**, which is `cx.screen()` in there. Menus, hints and dialogs stay on it, and a dialog there leaves the rest
  of the page in use.
- **It's clear** where nothing is drawn, so give it a `background`.
- **It has two pixels to a unit.** `Panel::new(320, 240).sharp(4.0)` is for one that's seen from near.
- **On a sprite**, `Sheet::shown(&screen, 320, 240).per_unit(screen.scale())` is as large in the scene as it is to what's in it. In the page,
  `element::picture(&screen)` shows it.
- **Out of reach:** `panel(&screen).reached(false)` keeps the pointer from it, as when whoever plays is too far away. Keys and screen
  readers still get to it. A wall in front of it doesn't stop a press by itself, so this is for that too.
- **Keys** go to what has the focus, as anywhere. Tab goes through a panel where it's written, while a scene shows it. The arrows and a controller
  stay on the panel, or off it, so bring the focus there and back with `ui.focus_key("door")`, by a shortcut or as someone walks up to it.
- **A screen reader** finds what's on it within the element it's written in, whether a scene shows it or not.

In a test, `activate_role` needs no scene. `click_key` presses it where it shows, so draw first:

```rust
let mut bench = Bench::new(Size::new(800.0, 600.0), |_handle, _window| Lab::new());
bench.act(|ui| ui.activate_role(Role::Button, "Door"));
assert!(bench.app().open);
if bench.draw(1.0 / 60.0).is_some() {
    bench.act(|ui| ui.click_key("door"));
    assert!(!bench.app().open);
}
```

**On something round or bent**, one picture goes over all of it with `Mesh::wrapped`, where you say where each part of the picture goes. This is the
glass of an old television, in 16 pieces across and 12 down:

```rust
let bulge = |spot: Vec2| {
    let place = (spot - 0.5) * 2.0;
    Vec3::new(place.x, -place.y, 0.3 * (1.0 - place.length_squared() * 0.5))
};
let glass = Mesh::default().wrapped(16, 12, Color::WHITE, bulge).pictured(&Arc::new(Cover::shown(&self.screen, 640, 480)));
```

It's pressed, dragged and scrolled just where it's seen, if no other model is in front. A drag goes on past the edge, as fast as it does over most of it. What's round the back
can't be pressed, but the focus and a screen reader still get to it. Some advice:

- Round a ball the picture is twice as wide as it's tall, as in `Panel::new(960, 480)`. Keep to the middle: everything is squeezed toward the
  top and bottom.
- What's across the line where the picture's sides meet is cut in two there. Something as wide as the whole picture, as a slider all the way
  round, jumps from one end to the other, and so does a narrower one that's dragged far past its end. In a scene that's itself on something round,
  a drag on a panel doesn't go over that line.
- Nothing in front of the glass stops a press, a frame round it or any other model, so make the glass only as large as what shows of it.
- `Mesh::ball` has the whole picture on each of its faces, so a panel there can't be pressed.

The kitchen sink's arcade has both.

**With a renderer of your own**, say in `Draws::draw` where it is, from the back to the front if there are several. The `Scene`s of guipui-2d and
guipui-model do that already, also with a `Stage` that's given what's `worn`:

```rust
let half = Projection::scale(Point::new(0.5, 0.5));
gpu.places(&Picture::from(&self.screen), half.then(Projection::translate(Point::new(0.25, 0.25))), WHOLE); // in the middle
```

A `Projection` takes a place on the panel to one on `place.target`, both 1 wide and 1 tall with `y` going down. Give a
`Rect` of the panel in place of `picture::WHOLE` if only that part of it shows. For what isn't flat, implement
`guipui::paint::bent::Bent` and give `gpu.shows(..)` a `Shows::bent(&picture, bent)`.
With `Shows::flat(..).deep(..)` the nearest at each point is pressed, and not the last that was given.

What it can't do:

- One that's shown in several places is pressed in the front one. Of a world shown at two sizes, that's the one drawn last.
- [Views of the system's own](native.md#views-of-the-systems-own) and `.desktop_blur(..)` don't show on it.
- It shows one `panel(..)` at a time: the first in the page.

## Making a game

Or a simulation, or a drawing: anything that goes on by itself. `guipui-2d` with its `live` feature has a scene behind the interface, and calls
you sixty times a second. This is all of one, with a picture that walks under the arrow keys:

```rust
use guipui::element::{Element, text};
use guipui::geometry::Point;
use guipui::ui::Ui;
use guipui_2d::frame::Frame;
use guipui_2d::live::{Live, run_live};
use guipui_2d::sheet::{Sheet, sprite};
use guipui_window::app::App;
use guipui_window::held::Input;
use guipui_window::{RunError, Window};

struct Walk {
    runner: Sheet,
    place: Point,
}

impl App for Walk {
    type Message = ();

    fn view(&self) -> Element<()> {
        text("Arrow keys, WASD or a controller").pad(16)
    }

    fn update(&mut self, _message: (), _ui: &mut Ui<()>) {}
}

impl Live for Walk {
    fn step(&mut self, input: &Input) {
        self.place += input.arrows() * 2.0;
    }

    fn draw(&self, frame: &mut Frame) {
        frame.draw(sprite(self.runner.row(1).at(frame.time()), self.place).scaled(4.0));
    }
}

fn main() -> Result<(), RunError> {
    let runner = Sheet::read(include_bytes!("runner.png"), 32);
    run_live(Window::default(), |_handle, _window| Walk { runner, place: Point::new(200.0, 200.0) })
}
```

```toml
guipui = { git = "https://github.com/wizebin/guipui", tag = "v0.18.0" }
guipui-2d = { git = "https://github.com/wizebin/guipui", tag = "v0.18.0", features = ["live"] }
guipui-window = { git = "https://github.com/wizebin/guipui", tag = "v0.18.0" }
```

- `step` is the rules. It's a sixtieth of a second on every screen, or as `steps` says.
- `draw` is the scene, from the back to the front. It's called for each frame, after the steps.
- `view` is the interface over it, as in any application. It's asked after each frame too, so a score in it is always the score.
- Everything else is `App`'s: `opened` for starting sounds, `closing` for saving, and the rest.
- `goes_on` says when there are steps. `Moves::Never` is for a pause or the end: nothing happens then, and it costs nothing, but it's still drawn
  again after a message. `Moves::OnInput` is for what moves only when someone does something, as a puzzle or a drawing.

A scene that's only a part of a page, or several of them, is a `Scene` you keep. See [below](#a-scene-in-a-page).

### What's drawn

```rust
frame.background(Color::srgb(0.1, 0.1, 0.2));
frame.draw(rect(Rect::new(20.0, 20.0, 12.0, 80.0), Color::WHITE).rounded(6.0));
frame.draw(circle((200.0, 120.0), 10.0, Color::WHITE));
frame.draw(line([(0.0, 0.0), (80.0, 60.0), (160.0, 20.0)], 3.0, theme.accent));
frame.draw(polygon([(300.0, 200.0), (340.0, 200.0), (320.0, 160.0)], theme.accent));
frame.draw(area(&heights, frame.size().height, theme.accent));
frame.draw(sprite(&self.coin, (240.0, 120.0)).scaled(3.0));
```

- A place is a `Point`, a pair, or a `glam::Vec2`. 0, 0 is the top left, `y` goes down, and a unit is a pixel of the interface, until a
  [camera](#the-camera) says otherwise. `frame.size()` is how large the scene is.
- What's drawn later is in front. `frame.layer(1)` puts what follows in front of every lower layer, whenever that's drawn. Layers are for
  when that's easier than drawing in order, and begin at 0.
- `circle`, `rect`, `line`, `polygon` and `area` are in `guipui_2d::shape`. `area` is what's between a line and a level: the ground, or what's under
  a chart's line.
- `.ring(2.0)` is only the edge of a circle or box. `.turned(angle)` turns a box or a sprite, in radians, clockwise. `line(..).closed()` goes back to its
  start. `.adds()` on anything makes what's behind it brighter, for fire and sparks.
- `Color::with_alpha` makes anything see-through.
- `frame.clipped(area, |frame| ..)` shows nothing outside of an area.
- Words are for `view`. `camera.on_screen(place, size, scale)` says where a place in the scene is on a screen of that size, for a label there. `scale` is
  `ui.scale()`, and only matters to a camera of `whole_pixels`. `App::resized` tells you the size.
- A `Point` has `unit`, `length`, `toward` and arithmetic. For more, use `glam` and the feature `glam` of `guipui`.

A thing of your own is drawn the same way once it's `Draw`:

```rust
impl Draw for Walker {
    fn draw(&self, frame: &mut Frame) {
        frame.draw(sprite(WALK.at(frame.time()), self.place).standing().flipped(self.speed < 0.0));
    }
}
```

### Sprites

A `Sheet` is a picture with smaller ones in rows and columns. `Sheet::read(bytes, 32)` has cells of 32 pixels, and `.cells(16, 32)` others.

- `sheet.cell(column, row)` is one of them, `sheet.part(x, y, wide, tall)` any part of it, and `sheet.whole()` all.
- `sheet.row(1)` is an animation: the cells of a row, without the empty ones at its end. `.per_second(12.0)` or `.lasting(0.5)` says how fast,
  `.once()` stays at the last, and `.at(seconds)` gives the one to show. `Frames::new(cells)` is any others.
- A sprite's place is its middle. `.standing()` has it between its feet. It's as large as its picture, unless `.scaled(3.0)`,
  `.stretched(1.0, 0.5)`, or `.sized(40.0, 40.0)`.
- `.flipped(true)` faces it the other way. `.tinted(color)` colours it, `.washed(color)` turns it towards a colour, as white for a moment when it's
  hit, and `.opacity(0.5)` fades it.
- Pixels stay sharp however large they are. One with an odd number of them has its middle in the middle of a pixel, so at their own size, or for what
  moves by less than a pixel, use a camera of [whole pixels](#the-camera), which has each sprite begin at one. `.smooth()` on a sheet is for what's painted or photographed.
- One that can't be read is pink and black squares, and the log says why. `Sheet::try_read` gives the error.

Art that never changes can be read as it's first needed, and used from anywhere:

```rust
static PEOPLE: LazyLock<Sheet> = LazyLock::new(|| Sheet::read(include_bytes!("people.png"), 32));
static RUN: LazyLock<Frames> = LazyLock::new(|| PEOPLE.row(1).lasting(0.6));
```

On the web, pictures in the program hold up the page. Put large ones in the folder `shipped`, and read them with `handle.load`.

### What someone does

`step` is given an `Input`, which says what's held and what just happened:

```rust
const JUMP: Control = Control::new(&[By::Place("Space"), By::Pad(PadButton::South)]);

if input.just_pressed(&JUMP) && self.grounded {
    self.speed.y = -8.0;
}
```

- `is_down`, `just_pressed` and `just_let_go` take a `Control`, which lists all there is to do it by. However short a tap is, one step hears it.
- `By::Place("KeyW")` is a key by where it is, whatever letters a keyboard has, by [a browser's name for
  it](https://developer.mozilla.org/docs/Web/API/UI_Events/Keyboard_event_code_values). `By::Letter('p')` is one by what's on it, `By::Pad` a controller's button,
  and `By::Mouse(RawButton::Left)` a mouse's, or a finger. `Control::from(vec![By::place(&name)])` is for one from your settings.
- `input.arrows()` is which way the arrow keys, WASD or a controller point, no longer than 1.
- `input.pointer()` is where the pointer is, and `camera.pointer(input)` where that is in the scene. Both are `None` until there's been one.
  `input.wheel()` is how far the wheel turned.
- `input.strokes()` is for drawing with: the lines drawn with the button or a finger since the last step. They begin where it was pressed, and have no
  gaps. `input.trail()` is everywhere the pointer went, pressed or not.
- What's pressed on a button of the interface is for that. While something in the interface has the focus, or a dialog or a menu is open, keys are for that too. The arrow
  keys give nothing the focus while a game goes on, but a press on a button does, so give the buttons that stay over a game `.focusable(false)`,
  and a shortcut each. Those of a [pause menu](#a-pause-menu) can have the focus, as they go away.
- `Input` has the first finger on the game, and whatever any controller does. For several fingers, as for a stick and a button on the screen of a phone,
  listen in `App::raw`. `input.pads()` has each controller by itself.
- What's pressed during a pause is heard once it's let go of and pressed again, so the Space that chose "Go on" is no jump.

### A pause menu

```rust
fn view(&self) -> Element<Msg> {
    let menu = column()
        .gap(12)
        .pad(24)
        .radius(12)
        .background(self.theme.surface)
        .focus_scope()
        .on_back(Msg::Pause(false))
        .child(button(&self.theme, "Go on", Tone::Primary).key("go-on").on_press(Msg::Pause(false)))
        .child(button(&self.theme, "Start again", Tone::Plain).key("again").on_press(Msg::Again));
    let over = column().fill().align(Align::Center).justify(Justify::Center).blocks_pointer(true).child(menu);
    let pause = button(&self.theme, "Pause", Tone::Quiet)
        .focusable(false)
        .shortcut(Key::Escape, Msg::Pause(true))
        .on_press(Msg::Pause(true));
    stack().fill().child(row().pad(16).child(pause)).child(self.paused.then_some(over))
}

// In its `Live`:
fn goes_on(&self) -> Moves {
    if self.paused { Moves::Never } else { Moves::Always }
}
```

With `focus_scope` the arrow keys and a controller move between its buttons, and the game has them back once it's gone. `on_back` closes it with
Escape, or a controller's button for going back.

### The camera

`frame.camera(camera)` is how what's drawn after it is seen:

```rust
let camera = Camera::seeing(13.0).toward(self.player.place).within((0.0, 0.0), (96.0, 13.0));
frame.camera(camera.slowed(0.4));
frame.draw(&self.hills);
frame.camera(camera);
frame.draw(&self.ground);
```

- `Camera::seeing(13.0)` shows 13 units from top to bottom in any window. `Camera::zoomed(2.0)` has two pixels to a unit, and a large window
  shows more.
- `toward` has a place in the middle, `within` stops at the ends of a level, and `slowed` is for what's far behind.
- `.whole_pixels(16.0)`, where a unit is 16 pixels of your art, keeps pixel art even and still as it scrolls. `Camera::default().whole_pixels(1.0)` is for a scene in the interface's own pixels. `sheet.per_unit(16.0)` has the sprites
  be as large as that says.
- `.y_up()` has `y` go up. Then `camera.way_of(input.arrows())` is which way the arrows point in the scene.
- To have the interface at the size things are on the screen, set another camera, or `Camera::default()`.

### Elements in a scene

A scene is an element, so what's made of elements goes between two of them in a `stack`. A camera takes both along:

```rust
let camera = Camera::seeing(450.0).toward(self.player);
stack()
    .child(drawn(camera, |frame, camera| draw_room(frame, *camera)))
    .child(camera.show((120.0, 80.0), tv)) // its corner is there, and it's as large as its units say
    .child(drawn(camera, |frame, camera| draw_what_is_in_front(frame, *camera)))
    .child(camera.pin(self.player + Point::new(0.0, -40.0), text("Miso")))
```

- `camera.pin(place, label)` keeps its size. The middle of its bottom edge is at the place.
- `camera.show(corner, element)` has it turned, zoomed and moved with the scene, and pressed as it is. Have a unit be about a pixel, as its sizes come
  out at whole units, and letters and borders are sized in units too.
- What's inside of it can be anything: another scene with a camera of its own, a model, or a page with buttons.
- For many at once, `stack().fill().motion(camera.motion())` is a layer of them, each `.absolute()` with its place as margins. Give words there a size, as
  they only have the layer's width to be in.
- For a camera that's worked out from an `Animated`, `.motion(move |input| look(along.get()).pose(input))`, and `frame.follow(along)` in the scene.

### Light

Light is a dark scene over the rest that multiplies it, with what shines added in it:

```rust
fn draw_light(frame: &mut Frame, lamp: &Point) {
    frame.background(Color::srgb(0.2, 0.2, 0.35)); // how dark it is where nothing shines
    frame.draw(circle(*lamp, 120.0, Color::srgb(1.0, 0.8, 0.5)).soft().adds());
}

stack().child(world).child(drawn(self.lamp, draw_light).blend(Blend::Multiply).decorative()).child(labels)
```

- It falls on whatever is under it, elements too. What's put after it isn't lit.
- White leaves what's there as it is, so draw what glows by itself, as a screen or a flame, in the light in white as well. Light can be elements too: put
  the `.blend` on a `stack` of the dark scene and a white box where a screen is.
- Nothing gets brighter than it was. For that, put another scene over it with `Blend::Add`.
- `.soft()` has a circle, a ring or a box fade from its middle to nothing at its edge. In black, it's a shadow.

### A picture within a scene

An element is over or under a whole scene. For a screen that's among the sprites of one, sorted, tinted and turned with them, show a [picture](#pictures) as a sheet:

```rust
let screen = Sheet::shown(&self.other, 320, 240).whole(); // any picture, such as another `Scene`
frame.draw(sprite(&screen, (120.0, 80.0)).turned(0.1));
```

The window rests once nothing in it moves. Nothing on it can be pressed, unless it's a [`Panel`](#panels).

### Pictures that change

`sheet.write(x, y, &pixmap)` puts another picture over a part of a sheet, in every copy of it, and only that part is sent to the GPU.

A `Paper` keeps what's drawn in it, for trails, what's left behind and drawing programs:

```rust
let paper = Paper::new(640, 360); // pixels
paper.draw(|frame| frame.draw(circle(place, 4.0, ink)));
frame.draw(sprite(&paper.sheet().whole(), middle)); // or `element::picture(&paper)`, in the page
```

- Each thing is drawn once, so it costs the same however much is in it. `frame.background(Color::TRANSPARENT)` empties it.
- It's only on the GPU, and only in the first window that shows it. Keep what was drawn as well if it can't be lost, or has to be saved.

`scene::icon(&cell)` shows a cell of a sheet in the interface, as what someone carries, from what the scenes have on the GPU already.

### What doesn't change

A `Kept` is sent to the GPU once. Drawing it costs the same however much is in it, and about as much as ten sprites, so it's for the ground, and for maps made of tiles:

```rust
let map = Kept::new(|frame| {
    for (place, tile) in &tiles {
        frame.draw(sprite(&self.cells[*tile], *place));
    }
});
frame.draw(&map);
frame.draw(map.at((320.0, 0.0)));
```

Its places are in the scene, as it has no size of its own, and a `background` in it does nothing. Keep it in your state, and make another when what's in it changes. For a map that changes often, have one for each part of it.

Ten thousand sprites that all move take a Mac's processor about 1 ms in each frame. Those of one sheet in a row are drawn together, so
fewer sheets are faster.

### A scene in a page

```rust
struct Arcade {
    game: Game,
    scene: Scene,
    steps: Pace,
}

// In its `App`:
fn view(&self) -> Element<Msg> {
    column().gap(12).child(scene(&self.scene).key("game").size(640, 360).label("The game")).child(self.scores())
}

fn moves(&self) -> Moves {
    if self.game.over { Moves::Never } else { Moves::Always }
}

fn frame(&mut self, seconds: f32, input: &mut Input, ui: &mut Ui<Msg>) -> bool {
    input.place_in(ui.layout().find("game").map_or(Rect::ZERO, |node| node.rect));
    self.steps.take(seconds, input, |input| self.game.step(input));
    true
}

fn show(&mut self, ui: &mut Ui<Msg>) {
    self.scene.draw(|frame| self.game.draw(frame));
    ui.set_root(self.view());
}
```

- It begins with `Scene::default()` and `Pace::per_second(60.0)`. The rules are a struct of their own, as the steps and the scene are borrowed while
  it's called.
- `App::show` is called as it opens, after each message, and after each `frame` that returns true, so the scene is never behind what's in `view`.
- `App::moves` says when `App::frame` is called, before each frame of the window. `Pace` makes steps of one length of that.
- To leave the interface as it is in a frame where only the scene changed, draw the scene in `frame` as well, and return false.
- `input.place_in(..)` has the pointer's places be from the scene's corner. A press on the scene is for the scene even where the page scrolls, but the
  wheel is for what scrolls. A finger that begins on it is
  the scene's too, and scrolls nothing. Where it's only to look at, `.keeps_drags(false)` lets the page scroll from it.
- `frame.size()` is how large the scene was last shown, so it's 0 the first time. Use a camera that's `seeing` so many units, or `drawn`, for what
  rests.

For a part of an interface that only draws itself, such as a waveform or a dial, `drawn` needs nothing kept:

```rust
fn waveform(samples: Arc<[f32]>) -> Element<Msg> {
    drawn(samples, |frame, samples| {
        let (size, step) = (frame.size(), frame.size().width / samples.len() as f32);
        let points = samples.iter().enumerate().map(|(at, sample)| (at as f32 * step, size.height * (0.5 - sample * 0.5)));
        frame.draw(line(points, 1.5, Color::WHITE));
    })
    .height(80)
}
```

It's drawn again when what it's given or its size changes, or in the next frame if it calls `frame.again()`. The closure can't capture
anything, so all it shows comes through what it's given. `frame.follow(&along)` reads a number of `cx.animated` and has it drawn again for as long
as that moves. Without a GPU it shows nothing.

`painted` does the same on the processor, and works everywhere: it's for what changes now and then. `strokes` is for lines alone, and works everywhere
too. `drawn` is for what moves, or has a great deal in it. Each
costs about 0.1 ms in each frame it moves, so have a hundred things that move in one of them and not in a hundred. [What costs most](#what-costs-most) has more.

### Test it

```rust
let mut bench = Bench::with_fonts(Size::new(960.0, 540.0), |_handle, _window| live(Game::new()));
bench.hear(&RawInput::key(RawKey::Known(Key::Right), "ArrowRight", true));
bench.draw(1.0 / 60.0);
assert!(bench.app().player.place.x > 0.0);

let at = Point::new(300.0, 200.0);
bench.hear(&RawInput::Pointer { position: at });
bench.hear(&RawInput::button(RawButton::Left, true, at));
bench.hear(&RawInput::key(RawKey::Known(Key::Character('p')), "KeyP", true));
bench.draw(0.5);
bench.picture(2.0).save_png("game.png")?;
```

- `RawInput`, `RawKey`, `RawButton` and `RawTouch` are in `guipui_window`, and `Key` in `guipui::event`.
- `RawInput::touch(1, RawTouch::Down, at)` is a finger, and then `Move` and `Up`.
- What's heard goes to the interface too, as in a window. A button or a key is held until the same with `false`.
- `bench.draw(0.5)` is a frame as if that long had gone by, with thirty steps in it. The first after a rest has one.
- `bench.run(0.5)` goes on for that long frame by frame, and what fades or moves in the interface does too. It draws nothing, so `bench.draw` after it
  for `bench.picture`.
- `bench.app()` is borrowed until you let go of it, so use it in a line of its own. For a function of yours that's given the bench, its type is
  `Bench<Running<Game>>`.
- The picture is see-through where nothing was drawn. A window is black there.

- It steps without a GPU too. `bench.draw` is then `None`, and the scene isn't in the picture.
- `bench.pads(&[pad])` has a controller do something.

### When it isn't enough

Go one step further for only what needs it, and leave the rest. `step`, `view` and all the other drawing stay as they are.

1. A `Material` changes how some of what's drawn looks, with WGSL of your own:

```rust
static SWAY: LazyLock<Material> = LazyLock::new(|| Material::new("
fn material(here: Here) -> vec4<f32> {
    let lean = sin(view.values[0].x + here.place.x) * (1.0 - here.within.y);
    return drawn(vec2(lean * view.values[0].y, 0.0));
}"));

frame.with(SWAY.values(&[frame.time(), self.wind]), |frame| frame.draw(&self.leaves));
```

- `drawn(away)` is what would be drawn that far away in the scene, and `here` says where in the scene, in the sprite and in the sheet this is.
  [`guipui_2d::material`](../crates/guipui-2d/src/material.rs) has all of it.
- `fn moved(place: vec2<f32>) -> vec2<f32>`, instead or as well, moves the corners of what's drawn. Use it for tiles, which would come apart if
  each leaned by itself.
- `.picture(&sheet)` gives it another picture to read with `given(at)`, as noise, or a scene that's `shown` for a mirror or water.
- It has no time of its own, so give it `frame.time()`. `drawn` has nothing outside of a sprite, a box or a line, so leave room
  in it for what leans, or for waves above still water. A polygon is the same everywhere.
- A mistake in it is in the log with its line, and what it's for is drawn without it. `SWAY.problem()` lets a test check there's none.
  The few that only a GPU finds are in a browser's console instead, and may leave the scene blank there.

2. `frame.raw` draws one thing with wgpu itself, between two others:

```rust
frame.draw(&self.behind);
frame.raw(|gpu, pass, around| gpu.shared(Water::new).paint(pass, around.camera));
frame.draw(&self.in_front);
```

3. A renderer of your own draws all of it. Leave `draw` empty, and put a [`raw`](#draw-on-the-gpu) of `guipui_wgpu::draws`, given what there is to draw, at the
   back of the `stack` in `view`. It has the same steps, input, tests and interface over it.

With `frame.raw`:

- It draws in the same pass as everything else. `guipui_2d::raw` says what a pipeline for it needs: `DEPTH` and `SAMPLES`, with the `FORMAT` of `guipui_wgpu::draws`. There's a depth and a
  stencil of its own for it.
- All of a scene goes to the GPU at once, so two `raw`s that write into one buffer both draw what the last one wrote. Have all the models in one
  `Stage`, or give each `raw` a buffer of its own.
- `gpu.shared(make)` keeps one of a kind for as long as the GPU is the same, such as pipelines. `around.camera` is the camera as a matrix, and
  `around.picture(&sheet)` a sheet as a texture. For one that's `shown`, call `frame.shows(&sheet)` before.
- A `Stage` of [`guipui-model`](#3d-models) can `prepare` and `paint` there. Make it `with_samples(device, queue, FORMAT, SAMPLES)`, in a struct of
  your own for `shared`.

### In 3D

A 3D game is a world of yours, which `App::frame` moves on and a `Draws` shows:

```rust
#[derive(Clone)]
struct Shown(Arc<Mutex<World>>);

impl PartialEq for Shown {
    fn eq(&self, other: &Shown) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Draws for Shown {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let world = self.0.lock().unwrap();
        Scene::new(world.camera, &world.models()).draw(gpu, place);
        false
    }

    fn drawn_from(&self) -> u64 {
        self.0.lock().unwrap().steps
    }
}

// In the application's `App`:
fn view(&self) -> Element<Msg> {
    stack()
        .fill()
        .child(drawn_by(self.shown.clone()))
        .child(safe_edges(&[Edge::Top], text(format!("{} points", self.score))))
        .on_pointer(|event| Msg::Touched(*event))
}

fn moves(&self) -> Moves {
    if self.over { Moves::Never } else { Moves::Always }
}

fn frame(&mut self, seconds: f32, input: &mut Input, _ui: &mut Ui<Msg>) -> bool {
    let mut world = self.shown.0.lock().unwrap();
    world.advance(seconds, input);
    let scored = world.score != self.score;
    self.score = world.score;
    scored
}
```

- `models` gives a `Vec<Placed>`, made anew for each frame, which the `Scene` borrows.
- `frame` returns whether the interface has to be made again. Only the score does that here, and the world is drawn either way.
- With `Moves::Never` it rests until something happens. A paused game that rests costs a phone nothing.
- In a test, `bench.draw(1.0 / 60.0)` draws a frame. It's `None` where there's no GPU, as on many servers. From then on `bench.picture(2.0)`, of a
  `Bench::with_fonts`, has the scene in it with the words over it. For the rules alone, call `advance` of the world.

### Good to know

- A browser compiles code as it's first run, which can hold up a page. Do whatever is heavy once while loading, as with one
  step of the physics, and call `sounds.open()` in `App::opened`.
- There are no random numbers in guipui. `fastrand` is a small crate for them, with its feature `js` for the web.
- To look round with the mouse, ask for `Request::HoldPointer(true)` as the user presses. The pointer is hidden and stays put, and
  `App::raw` hears `RawInput::Moved` with how far the mouse went. It hears `Held(true)` once it's so, and `Held(false)` when it's over, as
  after Escape in a browser. Let go of it for a menu, and as Escape is pressed elsewhere.
- `RawInput::Key` has the `place` of a key on the keyboard, such as `"KeyW"`, which is the same whatever letters are on it.
- `RawInput::Touch` is a finger before the interface has it. Ask `ui.claims(position)` as it goes down whether it's on a button.
- An interface laid out for one size of window fits others with `Window::zoom`: `Zoom { designed_for: Some(Size::new(1280.0, 800.0)),
  ..Zoom::default() }`. `Request::Zoom` changes it, as when a player wants larger letters. All places are told in the interface's pixels.
- Files that go along with the game, such as models, belong in a folder called `shipped` beside its `Cargo.toml`.
  `handle.load("creatures/crab.glb", Msg::Read)` gets one, on a phone, on a desk and from a page's host alike. A desk looks for the
  folder beside the program, or in a Mac application's `Resources`: put it there as you pack it. `asset("icons/coin.png", size)`
  shows a picture from it.
- `Window::frames` and `Request::Frames` say how many frames there are: as many as the screen shows, no more than `AtMost(60)`, or all
  there can be with `Free`, for measuring.
- `App::tick` and `idle` are for looking at something now and then, not for moving things.
- [Sound](#sound), [saving](#keep-something-for-next-time), [controllers](#controllers), [keys that are held](#keys-that-are-held),
  [what a finger feels](mobile.md#letting-a-finger-feel-it) and [the edges of a phone](mobile.md#the-edges-of-the-screen) each have a part of their own.
- For a game that's all interface, such as one of cards, there's no need for a scene: [animate](#animate) what moves.

## Animate

An element's `.motion(..)` moves, turns, sizes or fades it without laying anything out again. A number to move it by comes from
`cx.animated`, which the library keeps going between frames:

```rust
let along = cx.animated("along", 0.0);
along.aim(if *open.get() { 200.0 } else { 0.0 }, Feel::BOUNCY);
column().motion(along.motion(|x| Transform::NONE.moved((x, 0.0))))
```

`moved`, `scaled`, `turned` and `faded` add up, in any order. The rest of a `Transform`, such as the point it turns about, are its fields.

`aim` is for while rendering, and springs to its target from wherever it is. To set something off yourself, `play` some steps
from a button, a timer, an effect or a `Proxy`:

```rust
let steps = Steps::new()
    .ease_to(200.0, 0.3, Curve::Out)
    .wait(0.5)
    .spring_to(0.0, Feel::SMOOTH)
    .then(trips.update(|trips| *trips += 1));
button(&theme, "Go", Tone::Primary).on_press(along.play(steps))
```

- `then` does what it's given once the steps before it are over: a change to state, a `SideEffect`, or another number's `play`.
  Playing something else first forgets it.
- `.on_rest(Msg::Gone)` on the element tells the application each time its motion comes to rest, as for removing what faded out.
- `forever()` goes round again. `set(value)` puts a number somewhere at once.
- Use `aim` or `play` on a number, not both, as rendering again would aim it back.
- `animated_many("rows", count, |_| 0.0)` is one for each of several things.
- `motion_sized(|along, size| ..)` is for a look that depends on how large the element is.
- Where less motion is asked for, each spring and ease is at its end at once. A `wait` still waits, and what follows still happens.
- Layout doesn't follow a number, so what's around the element stays where it is.

### Letters and words

`.motion_each` moves each letter, word or line of a text by itself. It's laid out as ever, so the letters keep their spacing:

```rust
let letters = cx.animated("letters", 0.0);
letters.aim(1.0, Feel::SMOOTH);
text("A small deck").motion_each(Each::Letter, letters.motion_each(|along, part| Transform::NONE.faded(part.in_turn(along, 3.0))))
```

- `part.in_turn(along, 3.0)` is how far along this one is when they come one after the other, three at a time. `part.at` and `part.of` are for
  anything else, such as from the last or from the middle.
- `Each` is `Letter`, `Word` or `Line`. A word is what has spaces round it, so a run of Thai, Chinese or Japanese is one. Words in a script whose letters join, such as Arabic, stay whole. For a font that looks like handwriting, use `Word`.
- Each part is drawn by itself while it moves, so it's for titles and the like, not for pages of text.

### Swipes

```rust
row().on_swipe(SwipeWay::Sideways, move |swipe| match swipe.phase {
    SwipePhase::Began | SwipePhase::Moved => along.set(swipe.moved),
    SwipePhase::Ended if swipe.heading().abs() > 150.0 => along.play(leave.clone()),
    _ => along.play(Steps::new().spring_to(0.0, Feel::BOUNCY).from_speed(swipe.speed)),
})
```

- `heading()` is how far it would coast, so a short flick counts as much as a long pull.
- A finger scrolls instead wherever something nearer to it can still go that way. At the end of a list it's a swipe again.
- With a mouse it's a drag. Text that can be selected is selected instead.
- `.on_edge_swipe(Edge::Left, 24.0, ..)` only hears one that begins near that edge, and what's there can still be pressed.
- Give a button or a key for the same thing. A swipe is hard to find, and not everybody can make one.

`drawer(props, panel, page)` is a side panel made this way: a finger pulls it out from an edge and pushes it back.

**Pages to swipe between**, as under tabs, are a behavior you give your own elements, from `guipui_widgets::pages`:

```rust
let pages = pages(cx, PagesProps::new(*open.get(), 3, open.setter().into()));
let near = (0..3).filter(|place| pages.is_near(*place)).map(|place| pages.page(place, page_of(place)));
let mark = row().size(60, 3).background(theme.accent).motion(
    pages.along().motion(|along| Transform::NONE.moved((along * 60.0, 0.0))),
);
column().fill().child(pages.swiped(stack().expand(1)).children(near)).child(mark).child(tabs)
```

- They go to whichever is `open`, however it came to be: a finger, a tab of yours, or a link.
- `on_change` is told where a finger went. Opening another instead, or none, takes them there.
- `along()` is which page is in sight as a number that moves, for a mark, dots, or a background that changes on the way.
- `page_by(place, page, |away, size| ..)` has a page come and go another way, such as fading or turning.
- `PagesProps::feel` is how they spring.
- Pages that aren't open are kept from keys and screen readers. `is_near` says which need making at all.

### One thing in place of another

An element is gone as soon as it isn't rendered. `changing`, from `guipui_widgets::changing`, keeps what was there until what replaces it has
settled, for tabs, the steps of a form, panels and slides:

```rust
let change = changing(cx, "tab", *tab.get(), |tab| *tab, Feel::SMOOTH);
let page = |tab: &usize| stack().background(theme.surface).child(page_of(*tab));
let fade = change.along().motion(|along| Transform::NONE.faded(along));
stack().clip().children(change.before(page)).child(change.after(page).motion(fade))
```

- It keeps the value and not a picture, and `page` makes both from theirs. So each keeps what was typed in it and how far it was scrolled.
- After the value is what has to differ for it to be a change. With `|at| at.slide`, a new line on the same slide isn't one. Clone what can't be copied.
- What's leaving is kept from the pointer, keys and screen readers.
- Going back to it turns round from where it is. Going anywhere else ends the first change at once.
- The new one is over the old, so give it a background, or have the old one leave too.
- The `stack` is as large as the larger of the two until it's over. Give it a height if what's below mustn't move.

`along()` goes from 0 to 1, and how that looks is yours. Here one pushes the other out, from the side it's on:

```rust
let way = change.both().map_or(1.0, |(before, after)| if after > before { 1.0 } else { -1.0 });
let look = move |away: f32, size: Size| Transform::NONE.moved((away * way * size.width, 0.0));
let leave = change.along().motion_sized(move |along, size| look(-along, size));
let arrive = change.along().motion_sized(move |along, size| look(1.0 - along, size));
stack()
    .clip()
    .children(change.before(page).map(|page| page.motion(leave)))
    .child(change.after(page).motion(arrive))
```

`change.both()` is what was before and what's after, while there's a change. For one that grows a little as it comes, have `look` be
`Transform::NONE.faded(along).scaled(0.9 + along * 0.1)`.

A wipe, or anything else that isn't moving, sizing or fading, is a [shader](#shaders):

```rust
const WIPE: &str = "fn effect(uv: vec2<f32>) -> vec4<f32> { return shown(uv) * step(uv.x, view.values[0].x); }";

let (wipe, along) = (Shader::new(WIPE), change.along().clone());
let arriving = change.after(page).effect_by(move |_| Effect::new(wipe.clone()).values(&[along.get()]));
```

For a picture that grows from its thumbnail, give each a `Place` of its own with `place_in`, and the large one the motion between them:

```rust
let (small, large) = (cx.memo("small", (), Place::default), cx.memo("large", (), Place::default));
photo().place_in(&large).motion(along.motion(between(&small, &large)))
```

`between`, from `guipui::animation`, is at `small` with 0 and where the picture itself is with 1, stretched from the one's shape to the other's. What moves a
page isn't counted, so have the picture over both.

Pages that follow a finger are [`pages`](#swipes), which goes past those between. This goes straight there.

## Fonts

The interface is written in the first of `Window::families` that there is. Inter comes first, which a phone and a browser get from
guipui, and a computer has only if it's installed: without it a Mac shows its own. So words can be a little wider on a phone than in a
picture made by a test.

```rust
let window = Window {
    families: vec!["System Font".to_owned(), "Roboto".to_owned()], // what the phone's own applications have
    extra_fonts: vec![include_bytes!("../fonts/MaterialIcons.ttf").to_vec()],
    ..Window::default()
};

text("\u{e88a}").font("Material Icons").font_size(24).label("Home")
```

- `fonts` are your own to write everything in, and `families` then goes unused.
- `extra_fonts` leave that as it is, and are for what asks for one by name with `.font(..)`, as an icon does.
- An icon can also be an `svg`, which takes the color you give it and needs no font.
- Chinese and Japanese draw many of the same characters in different ways. Where it's known which one some text is in, say so with
  a font, such as `PingFang SC`, `PingFang TC` or `Hiragino Sans` on Apple's systems. Without one, an iPhone goes by the languages its owner has
  chosen, and a Mac takes them for simplified Chinese.

## Shaders

A `Shader` is WGSL with an `effect` that says what colour each place of an element is. An `Effect` is one with up to
eight numbers for it to read:

```rust
const FADE: &str = "
fn effect(uv: vec2<f32>) -> vec4<f32> {
    return shown(uv) * smoothstep(0.0, view.values[0].x, uv.y);
}";

column().effect(Effect::new(Shader::new(FADE)).values(&[0.3])).child(list)
```

- `shown(uv)` is the colour drawn there, linear and premultiplied. `view` has the `size`, `scale`, `time`, `pointer` and
  `values`. `guipui::paint::shader` describes each.
- One that uses the time needs `.moving()`, which draws every frame. One that draws outside the element, as a glow does,
  needs `.reach(pixels)`.
- `ui.set_overlay(Some(effect.into()))` puts one over the whole window. One that moves things about, such as a curved screen,
  is an `Overlay` with a `bend`, so that presses land on what's seen under them.
- `.effect_by(|input| ..)` works one out for each frame. Its `input` says where the pointer is and where and when the last
  press was, anywhere in the window, so an effect can answer them without rendering anything again.
- A mistake in the source is printed with its line, and kept in `shader.problem()`. The element then shows unchanged.
  `guipui_wgpu::effects::problem_in(source)` lets a test check there's none.
- An element with an effect is drawn apart and then put in place, which costs more than drawing it directly. Use them for
  the few things that need one, not for every row of a list.
- With no GPU, and in Bevy, elements show unchanged.

The kitchen sink's Shaders page has foil, water, burning, and an old television over the whole window. Its Living backdrop
is a gradient that leans to the pointer and ripples from presses and keys.

## Work in the background

Give slow work to the `Handle` that `run_app` gives, and hear what came of it as a message:

```rust
Msg::Open(path) => {
    self.status = Status::Loading;
    self.handle.work(move || Msg::Opened(read(&path)));
}
Msg::Opened(Ok(document)) => self.document = document,
Msg::Opened(Err(why)) => self.status = Status::Failed(why.to_string()),
```

It's done on a thread of its own, or in a browser, which has none, once the page has drawn. `send_after(wait, message)` is a
timer. A thread you keep can `send` through a clone of the handle at any time, which wakes the window and calls `update` as for
a message from the interface.

These methods of `App` hear of the rest:

| | |
| --- | --- |
| `opened` | Once, with the interface in place. |
| `idle` | After anything has happened, and not otherwise. Return true if there's something new to show. |
| `tick` | How often `idle` should run at least. It's asked again whenever anything happens, so it can be often only while something moves. Also for a clock, or for what's done once nobody has touched the application for a while. |
| `started_again` | Another copy was started, where `Window::only_copy` lets there be only one. |
| `dropped` | A file dropped where no element takes it. |
| `close_requested` | The user is closing the window or quitting, or a Mac is logging out, and which. Return false to keep it open. |
| `closing` | Once, as it closes, also when it's asked to stop with `SIGTERM`. Not after a crash or Force Quit. |
| `showing` | It was hidden, left or covered, or came back. |
| `preferences` | Dark or light and what else the user prefers, as it opens and as that changes. |
| `raw` | Every key and button, before the interface has it, for a game or for controlling another computer. Return true to keep one from the interface. |
| `show` | Whenever there may be something new to show. It sets the root to `view()`, unless you do more or less in one of your own. |

`run_hooked` is what `run_app` is made with. It takes the same as closures, in a `Hooks`, and suits something small.

## Control the window

`Window` says how it opens. Besides its title, size and `background`:

| | |
| --- | --- |
| `position` | Where its top left corner goes, in logical pixels of the desktop. |
| `decorated: false` | No title bar or border, for one that draws its own. |
| `resizable: false` | A fixed size. |
| `transparent: true` | What's behind shows through a see-through `background`. Needs a GPU. |
| `display` | The screen to open in the middle of, by its id in `windows.displays()`. |
| `cover: true` | Covers that screen, menu bar and all. |
| `on_top: true` | Stays over other windows. |
| `every_desktop: true` | Shows on every desktop, and stays out of Mission Control, on a Mac. |
| `takes_focus: false` | The application in front stays there, on a Mac. See [below](#a-window-that-floats). |
| `passes_through: true` | What's behind gets the presses, scrolling and dragged files that nothing in the interface takes. Only on a Mac. |
| `visible: false` | Opens hidden, to show later. |
| `in_dock: false` | Stays out of the Dock or taskbar. |
| `icon` | An `Icon` of RGBA pixels, for Windows and Linux. macOS uses the bundle's. |
| `software: true` | Draws on the CPU. It takes about half the memory, and more of the processor while anything moves. |
| `accessible: false` | Hides the interface from screen readers. |
| `hints: None` | No tooltips. Given a `Hints`, how they look and how long they wait. |
| `options` | How the interface behaves, as an `Options`: whether Tab moves the focus, for one. |
| `inspector: true` | F12 outlines what's under the pointer, and Shift with F12 shows how long frames take. Debug builds have them already. |
| `controllers: false` | Ignores game controllers. Looking for them wakes an idle application twice a second, though not on a phone. |

While it's open, change it from any thread with a `Request` through the `Handle`:

```rust
fn close_requested(&mut self, _why: Closing, _ui: &mut Ui<Msg>) -> bool {
    self.handle.request(Request::Visible(false));
    false
}
```

`close_requested` is asked when the user closes the window, and returns false to keep it open, as to ask about unsaved work
or to stay in the tray. `Request::Close` closes it without asking. The others are `Title`, `Visible`, `Focus`, `Minimize`,
`Maximize`, `Move`, `Resize`, `Fullscreen`, `Cover` (over the whole screen, with no space of its own on macOS), `OnTop`,
`ClickThrough` (the pointer goes to what's behind), `ShowFile` (in the file manager) and `Drag` (from a press on your own title bar, moves the window with the
pointer). `Visit` opens a web page in the user's browser.

### A window that floats

A palette, a shelf or a pet that walks about, on a Mac:

```rust
let window = Window {
    background: Color::TRANSPARENT,
    transparent: true,
    decorated: false,
    in_dock: false,
    on_top: true,
    every_desktop: true,
    takes_focus: false,
    passes_through: true,
    ..Window::default()
};
```

- With `takes_focus: false`, a field takes the keyboard while it has the focus, and what has `on_dismiss` while it's open. A press on
  another application closes the latter.
- With `passes_through`, what hears presses, hovering or scrolling, or has `blocks_pointer`, takes the pointer. While anything with
  `on_dismiss` is open, the whole window does.
- `.desktop_blur(BlurMaterial::Menu)` blurs the desktop behind an element with a partly clear background.
- `free` of a display in `windows.displays()` is what the menu bar and the Dock leave of it. `App::windows` is called as displays change.

### Links into it

A link opens an application at a place in it. `https://example.com/people/3?tab=notes#phone` in a browser and
`ourapp://people/3?tab=notes#phone` on a desktop come to the same `Link`, and the front page is an empty one:

```rust
fn link(&mut self, link: &Link, _ui: &mut Ui<Msg>) {
    let mut place = link.segments();
    self.open = match (place.next(), place.next()) {
        (Some("people"), Some(id)) => id.parse().ok(),
        _ => None,
    };
    self.search = link.get("find").unwrap_or_default().to_owned();
}

fn address(&self) -> Option<Link> {
    let page = self.open.map_or_else(Link::default, |id| Link::new(&format!("people/{id}")));
    Some(if self.search.is_empty() { page } else { page.with("find", &self.search) })
}
```

`address` says where it is now, which a browser shows. Another path is a step to go back over, for Android's Back too, and another query or
fragment only changes the address, so typing in a search leaves no trail. Use the path for which page it is, the query for how
it's shown, and the fragment for a spot in it, or for what a server shouldn't be sent.

Anyone can make a link, and following one takes a single press. Show things for it, and never do them: `delete/3` may open a
person with a question, and no more.

- **In a browser**, the host has to give `index.html` for every path that isn't a file, and that page needs `<base href="/">`
  first in its head, or whichever folder it's in. For a host that can't, set `Window::hash_links`, and addresses are like
  `example.com/#/people/3`.
- **On a desktop**, set `Window::scheme` to a name that's only yours, such as `ourapp`, and have the system know of it.
  On a Mac that's `CFBundleURLTypes` in the bundle's `Info.plist`. On Linux it's a `.desktop` file with
  `MimeType=x-scheme-handler/ourapp;` and `Exec=ourapp %u`. On Windows an installer writes it to the registry, under
  `Software\Classes\ourapp`.

A link goes to the copy of the application that's already open, and brings it to the front. On Windows and Linux the system
starts another copy for it, which passes the link on and returns from `run`, so do little before `run`. For a copy of its own
for each link, set `Window::links_reuse_window` to false; a Mac always uses the open one. Starting the application without a
link still opens another copy.

### One copy at a time

Starting an application twice opens it twice, except from a Mac's Finder or Dock. To have only one, give it a name that nothing else
has:

```rust
Window { only_copy: Some("com.example.pages".to_owned()), ..Window::default() }

fn started_again(&mut self, started: &Started, _ui: &mut Ui<Msg>) {
    self.open(started.arguments.iter().map(|argument| started.folder.join(argument)));
}
```

The second copy hands over what it was started with and returns from `run`, and the first comes to the front. A link still
goes to `link`. Each user of the computer has a copy of their own. On Linux it needs `XDG_RUNTIME_DIR`, which a desktop sets, and
without it another copy opens, with a warning in the log.

### Narrow or wide

An application that's laid out in another way when there's little room keeps its size:

```rust
fn resized(&mut self, size: Size, _ui: &mut Ui<Msg>) -> bool {
    let narrow = size.width < 600.0;
    std::mem::replace(&mut self.narrow, narrow) != narrow
}
```

It's told before the first frame and before each at another size, and returns whether to call `view` again. A component has
`cx.screen()`, and `.on_layout(|rect| ..)` tells how large any one element came out, once it has been laid out.

### Hidden, covered or left

An application whose window can't be seen can stop what's only worth doing for someone to see, and one with secrets can lock
itself when it's left:

```rust
fn showing(&mut self, showing: Showing, _ui: &mut Ui<Msg>) {
    self.paused = !showing.seen;
}
```

It's told as that changes, for all of its windows together. `Showing::AT_FIRST` is how it's taken to start. Windows never says
that a window is covered by others, only that it's minimised or hidden, and Wayland says neither.

On a Mac, pressing the icon in the Dock brings back the main window if every window is hidden or minimised. Elsewhere a hidden
window has nothing to press, so give it a tray icon, or `only_copy` so that starting it again brings it back.

### Several windows

`App::windows` is called whenever something may have changed, to open other windows, change what they show and close them:

```rust
fn windows(&mut self, windows: &mut Windows<Msg>) {
    if !self.settings_open {
        return windows.close("settings");
    }
    if let Some(ui) = windows.ui("settings") {
        ui.set_root(settings(self));
    } else {
        let window = Window { title: "Settings".to_owned(), width: 400, height: 300, ..Window::default() };
        windows.open("settings", window, settings(self));
        windows.on_close("settings", Msg::CloseSettings);
    }
}
```

- Each window has an interface of its own, and their messages all go to `update`, with the main window's interface.
- It's called often, so set a new root only when the state has changed since the last one.
- Closing the main window closes the application. Without `on_close`, the user closing another just closes it.
- `windows.request(name, ..)` does to that window what `Handle::request` does to the main one.
- To cover every screen, open one with `cover: true` for each of `windows.displays()`, as [`examples/screenshot`](https://github.com/wizebin/guipui/tree/main/examples/screenshot) does.

### No console on Windows

Windows opens a console beside any program that isn't marked as having a window of its own. Rust leaves that mark to the
program, and a library can't make it, so put this first in `main.rs`:

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
```

The condition keeps the console in debug builds, where it shows what's printed.

### When it's shown again

`App::view` is called for the first frame, and after each message, dropped file, link, tray event, controller's change, change in
`showing`, and request to close. After `idle` and `resized` it's only if they return true. What moves by itself, or changes inside a component,
doesn't need it. An application that shows some other way, or skips what changes nothing, has its own `App::show`.

### Notifications

Send them with a crate such as [notify-rust](https://docs.rs/notify-rust). A Mac shows them only from an application in a bundle.

## Menus and shortcuts

Offer what the menus do as commands on the root element, then name them in menus:

```rust
column()
    .command(Command::simple("save", "Writes the file.", Msg::Save).shortcut(Shortcut::main(Key::Character('s'))))
    .command(Command::simple("snap", "", Msg::Snap).title("Snap to grid").checked(self.snapping))

let menus = vec![
    Menu::new("File").command("save"),
    Menu::new("View").command("snap").separator().menu(Menu::new("Zoom").commands(["zoom_in", "zoom_out"])),
];
run(Window { menus, ..Window::default() }, view(&app), on_message);
```

Put `.help()` on a Help menu, and macOS adds its search to it.

`Shortcut::main` holds Command on a Mac and Control elsewhere, and `.also(..)` gives a command a second one. Titles, ticks,
shortcuts and whether an item can be used follow the commands by themselves. `Request::Menus` changes the menus later.

- **macOS** always has a menu bar. guipui adds the application and Window menus round yours, in the words of `Window::menu_words`, and Quit asks
  `close_requested` first.
- **Windows** gets one when there are menus.
- **Elsewhere** `NATIVE_MENUS` is false: draw the same menus with `guipui_widgets::menu_bar`.

While a text field has the focus, Undo, Cut, Copy, Paste and Select all in a menu act on the field if their shortcuts are
the usual ones.

To let people change shortcuts, show `guipui_widgets::shortcuts` with `ui.commands()` and a `Keymap`. It gives back the
changed `Keymap`: pass that to `ui.set_keymap(..)`, and the menus, the palette and the keys all follow. Save it with
`keymap.to_string()` and read it with `Keymap::parse(..)`, which skips lines it can't read. A command's name is what's saved,
so keep names the same between versions. To show a shortcut, print it: `format!("{shortcut}")` is ⇧⌘C on a Mac and Ctrl+Shift+C
elsewhere. For a control of your own, `.on_shortcut(..)` hears every key while focused.

### Editing text

What keys do in text are commands too, such as `text.line_start`. `TextCommand::all()` lists them with their usual keys,
which differ between Apple's systems and the rest. The same `Keymap` changes them, with a line for each and as many keys as
you like:

```text
text.line_start = cmd+left, home
text.delete_to_line_start = cmd+backspace
text.select_next = ctrl+d
```

`ui.select("field", 4..9)` focuses a field and selects those bytes of its text, as for the next thing found. A field whose value is
set from outside keeps its cursor where it was, or at the end of what's shorter, so call it after the new value is there.

`.line_height(1.6)` says how far apart lines are, as so many times the size of the letters, and `.paragraph_space(8)` leaves room
between paragraphs. Both are for fields as well as `text` and `rich`.

`.multiline().enter_submits()` is for writing messages: Enter does what `on_submit` says, and Shift+Enter starts a line.

`.on_edit(..)` hears what each edit did, as `Edits`: which bytes went, what replaced them and where the cursors are. To have
something of yours stay with a place in the text, as a bookmark or a comment does, give its place to `carried`:

```rust
Msg::Edited(edits) => self.bookmarks.iter_mut().for_each(|bookmark| *bookmark = edits.carried(*bookmark)),
```

To have the commands in `guipui_widgets::shortcuts` beside your own, add `TextCommand::infos()` to its commands. `.on_keys(..)` on an
element hears each key and the command it ran, as the kitchen sink's Text keys page shows.

While it's typed in, text has first go at a key that's also a command of yours. The code editor takes more than a field does, such
as Cmd+Enter or Ctrl+Enter for a new line below: give it an `on_submit` to have those, or change either with a `Keymap`.
A line in the log says so when it happens.

A `Language` says what the code editor colours. Make one from words, or around a parser:

```rust
let recipes = Language::new("Recipes").keywords(["mix", "rest", "bake"]).comment("#").quote("\"");
let parsed = Language::parsed("Mine", |source| my_parser(source));
```

A parser gives back `(Part, Range<usize>)` for each piece that isn't plain, in order, by its bytes. `Part::Own(color)` is for
anything the theme has no colour for. Rust, JavaScript, Python, SQL and JSON come ready made.

There are three ways to change how text behaves, from the simplest:

1. `Extras` on the code editor switches its line numbers, matches, brackets and closing pairs on and off.
2. A `Keymap` changes which keys run which commands.
3. A `Plugin` adds something new, to any field or selectable text with `.plugin(..)`, or to the editor with `plugins`:

```rust
Plugin::new("chores")
    .marks(move |writing| todos(writing.text, color))
    .command("chores.sort_lines", "Sort lines", Shortcut::new(Key::Function(5)), sort_lines)
```

`marks` colours places behind the text, `command` is a function from the text and its cursors to `Edits`, and `typing` can do
something else with what's typed. A plugin only looks and answers, so undo and several cursors work without it knowing. Marks
are worked out each time the text is drawn, so keep them quick.

### Undo in a document

A field undoes its own typing, and leaves the keys to your commands once it has none to undo. For a document, keep a `History` of what each step should bring back, and give it the state from
before each change:

```rust
use guipui::history::{Change, History};

struct App {
    page: Arc<Page>,
    history: History<Arc<Page>>,
}

fn update(&mut self, message: Msg) {
    match message {
        Msg::Add => {
            self.history.record("Add a box", self.page.clone());
            Arc::make_mut(&mut self.page).add();
        }
        Msg::Wide(wide) => {
            self.history.record(Change::new("Resize").run("wide"), self.page.clone());
            Arc::make_mut(&mut self.page).wide = wide;
        }
        Msg::LetGo => self.history.end_run_at(&self.page),
        Msg::Undo => {
            if let Some(page) = self.history.undo(self.page.clone()) {
                self.page = page;
            }
        }
    }
}
```

Changes with the same `run` are undone as one until `end_run_at`, which belongs in `.on_let_go(..)` around the sliders and `number_field`s that
make them, and leaves no step if nothing is different after all. For a history of only what each step changed, `undo_with` and `redo_with`
are given that to put back, and take what was there instead. `undo_label()` is for a menu, as in "Undo Resize". It keeps 300 steps; `most_steps` and `most_weight` change that, and
`rejoins` lets a run go on if the same thing changes again soon after.

### Styled text

A `RichText` is some text and how parts of it look:

```rust
let words = RichText::from("Read ")
    .styled("the guide", TextStyle::new().underline().link("guide"))
    .and(" before you ")
    .styled("start", TextStyle::new().bold());
rich(words).on_link(|to| Msg::Open(to.to_owned()))
```

A link looks only as its style says. It can be pressed, reached with Tab and found by a screen reader.

Elements go among the words, and wrap with them. Text with nothing else to it joins the words around it, keeping its own
size, weight, font and colour:

```rust
text("Press ").child(keycap("Ctrl")).child(" and ").child(text("hold").weight(700)).child(" it.")
```

`rich_input` edits a `RichText` as `input` does a `String`. `on_rich_change` is told what it would become after each edit, and
undoing brings styles back too. What's copied keeps its styles, in another field like it and in other applications.
`rich_editor` in `guipui_widgets::rich` is one with buttons. For buttons of your own, press a
`Restyle`, which goes to whatever is selected:

```rust
let bold = TextStyle::new().bold();
let field = rich_input(&words).on_rich_change(|words| Msg::Wrote(words.clone())).on_selection(|now| Msg::Selected(now.clone()));
let button = button(&theme, "Bold", Tone::Plain).on_press(Restyle::Toggle(bold)).focusable(false);
```

The button mustn't take the focus, or nothing would be selected. `now.style(&words)` in `on_selection` says what's true of
all that's selected, for showing which buttons are on.

### Markdown

With the feature `markdown` of `guipui-widgets`:

```rust
markdown(MarkdownProps::new(reply.as_str(), Callback::new(Msg::Open)))
```

It has headings, lists, tasks, quotes, tables, links, and code in the colours of its `Language`. Give it more as more arrives: what's
half written is shown as far as it goes. HTML is shown as it's written, and a picture as a link, so nothing is fetched. A
link's address is whatever the Markdown says, so look at it before opening it.

### An editor of your own

When a field won't do, any element can be somewhere to type. `.text_entry(TextEntry { .. })` says what's in it and where its
caret is, for a phone's keyboard, an input method and a screen reader. What's typed comes to `on_text` and `on_key`, what an
input method is composing to `on_compose`, and what a phone's keyboard or a screen reader changed to `on_replace`. Give it the
`lines` too, from `TextMeasure::lines`, for a screen reader to follow the caret.

### In the tray

With the `tray` feature of `guipui-window`, an application can have an icon in the menu bar on macOS, the taskbar on
Windows, or the panel on Linux. Its menu names commands, as the menu bar's do:

```rust
let menu = Menu::new("Drawing").command("show_window").separator().command("quit");
let tray = Tray::new("Drawing", canvas.pixmap().into()).template().menu(menu);
run_app(Window { tray: Some(tray), ..Window::default() }, |handle, _| App::new(handle))
```

- `Request::Tray` changes it later, such as `.words(Some("0:07".to_owned()))` for words beside the icon, or takes it away
  with `None`.
- Pressing the icon opens the menu, whose commands run even while a dialog is open in the window. To do something else, such
  as show a panel under it, add `.hears_presses()` and use `App::tray`: it's told where the icon is, and the menu moves to
  the other mouse button.
- To live in the tray, set `visible` and `in_dock` to false, and hide the window when it's closed. Command and Q still quits:

```rust
fn close_requested(&mut self, why: Closing, _ui: &mut Ui<Msg>) -> bool {
    self.handle.request(Request::Visible(false));
    why != Closing::Window
}
```

- On Linux there's no saying where the icon is, some desktops show no tray without an extension, and the desktop decides
  which button opens the menu. Under Wayland a window can't be hidden, or brought to the front by the application.

[`examples/kitchen-sink`](https://github.com/wizebin/guipui/tree/main/examples/kitchen-sink) has a menu, and [`examples/screenshot`](https://github.com/wizebin/guipui/tree/main/examples/screenshot) a panel.

### From any application

`guipui-hotkeys` listens for shortcuts while another application is in front. Add it only if you need it:

```rust
let mut hotkeys = Hotkeys::new(move |name| handle.send(Msg::Pressed(name.to_owned())))?;
let refused = hotkeys.set([("capture", Shortcut::main(Key::Character('a')).alt().shift())]);
```

- Make it in `App::opened`, and keep it: dropping it stops listening.
- `set` replaces what it listens for, and gives back those it couldn't have and why, such as when another application
  has them. Tell the person, and let them choose another.
- Every application loses a key while you have it, so each needs Control, Alt or Command, or to be a function key. Three
  held keys are the least likely to be missed.
- While a person is choosing a shortcut, `hotkeys.pause(ui.takes_shortcuts())` lets the old one through.
- macOS asks for no permission. On Linux it needs X11: under Wayland, applications can't do this, and `Hotkeys::new`
  says `Unsupported`.

[`examples/screenshot`](https://github.com/wizebin/guipui/tree/main/examples/screenshot) does all of this.

### Keys that are held

A shortcut happens as its key goes down. To know how long a key is held, listen for both ends of it:

```rust
column().on_key_change(|change: &KeyChange| Msg::Steer(change.key, change.down))
```

- It hears keys while the focus is within the element, or nowhere.
- For a game, [`Input`](#what-someone-does) is simpler.
- Each key goes down once, however long it's held, and letters are in lower case.
- Leaving the window lets go of everything, so nothing is stuck when it comes back.

### Pens

A `PointerEvent` has a `kind`, and a `pressure` from 0 to 1, which is always 1 from a mouse. Pressure comes from a tablet on
macOS, from a pen or finger that can tell on Windows, and from a pen in a browser. On Linux a pen is a mouse, and in Bevy too.

### What the system is set to

A component without a theme provided follows the system, as `Theme::of(&cx.preferences())` does anywhere else. An application that
keeps its own theme is told as the window opens and at each change:

```rust
fn preferences(&mut self, preferences: &Preferences) -> Option<Msg> {
    Some(Msg::Preferences(*preferences))
}
```

- `dark` is None where the system doesn't say, as on a Linux desktop without a settings portal.
- `less_motion` ends entrances at once. For movement that never rests, check `input.less_motion` in `.motion` or `.effect_by`.
- On macOS and Windows a change to movement or contrast is seen when a window next gets the focus.
- In Bevy, call `ui.set_preferences(..)` from the application.

## The clipboard and files

Text fields copy and paste by themselves. For a button or a command, `copy(text)` is something to do when it's pressed, and
`copy_with(|| ..)` works its text out only then. In `App::update`, the `ui` it's given has the clipboard:

```rust
let clipboard = ui.clipboard();
clipboard.write_clipboard("just text");
let files = clipboard.read_files();
let picture = clipboard.read_kind("image/svg+xml");
clipboard.write_kinds(&svg, &[("image/svg+xml", svg.as_bytes())]);
```

- Look for files first: the text beside a copied file is only its name.
- `write_files` copies files, to be pasted in a file manager. `Request::ShowFile(path)` shows one there, picked out in its
  folder.
- `write_kinds` gives text along with richer kinds, named by MIME type, so whatever is pasted into can choose.
- Away from the interface, `SystemClipboard` in `guipui_host::clipboard` is the same one. For that, add `guipui-host` to
  `Cargo.toml` as you did the others. A test can give its `Ui` a `MemoryClipboard`
  with `set_platform`, and look at what's in it.

All of it works on macOS, Windows and Wayland. X11 has text and files but no other kinds, and a browser only text.

An element takes files dragged from other applications with `.on_drop`, and `.on_files_over` says when they're over it:

```rust
column()
    .on_files_over(|over| Msg::Over(over.is_some()))
    .on_drop(|files, _| Msg::Open(files.to_vec()))
```

- Both are given a `FilesOver`, with the `position` from the element's corner and its `size`. `over.along(Axis::Vertical)` is how far down
  it that is, from 0 to 1, for showing where they would land. `on_files_over` is given None once they've gone.

- A `File` has a name, a size and `read()`. It has a path too, except in a browser.
- `App::dropped` is given each file dropped where no element takes it.
- X11 doesn't say where files are, so `position` is None, and they go to the last element that takes any.

Files leave the same way, on macOS and Windows, with `.drag_files`:

```rust
row().drag_files(move || vec![File::held("notes.txt", notes.clone())])
```

- It's asked for the files as the drag begins. One with no path is written to a temporary folder first, so what receives it can
  read it.
- Elsewhere nothing happens, so give another way too, such as a Save button. A host of your own finds the files at
  `ui.take_carried_out()`.

To open and save, turn on `guipui-window`'s `dialogs` feature, without which there's no `guipui_window::dialog`. The answer comes on another thread, so send
it as a message:

```rust
let Some(waker) = self.handle.waker() else { return };
let (chosen, told) = (self.handle.clone(), self.handle.clone());
Dialog::new().kind("Pictures", &["png", "jpg"]).open(waker, move |file| chosen.send(Msg::Chosen(file)));
Dialog::new().name("notes.txt").save(waker, contents, move |saved| told.send(Msg::Saved(saved.is_ok())));
```

`Dialog` is in `guipui_window::dialog`. For what's too large to hold, `save_place` only asks where, and `open_folder` asks for a
folder. A browser has neither.

In a browser, opening shows the page's file picker and saving downloads. The `Files` demo in the kitchen sink does all of
this.

### Keep something for next time

`Store` keeps words by name: files in the application's own folder on a desk or a phone, and what the browser keeps for the
page on the web.

```rust,ignore
let store = Store::own("com.example.notes").unwrap_or_else(|_| Store::in_memory());
store.write("settings.json", &serde_json::to_string(&settings)?)?;
let kept: Option<String> = store.read("settings.json")?;
```

- `read` gives `None` for what was never written, and an error for what's there and can't be read. Don't write over that unasked.
- `write` leaves what was there before if it's stopped halfway. It's done at once, so keep what's written often small.
- Make it once and give it to the application, and a test can give it `Store::in_memory()`, or `Store::at(folder)` for a folder.
- A browser keeps it in `localStorage`, as `com.example.notes/settings.json`: about 5 MB for each address, and a different port is another
  address. It forgets it all if it's told to.
- For what's larger or isn't words, on a desk and a phone, `folder::own_folder` gives the folder itself.

## Controllers

A controller moves the focus and presses things with nothing to set up. To read it yourself, as a game would, use
`App::pads`. It's given every connected `Pad`, with its sticks, triggers and buttons, each time one changes:

```rust
fn pads(&mut self, pads: &[Pad], _ui: &mut Ui<Msg>) -> bool {
    self.game.steer(pads);
    self.game.is_playing()
}
```

Returning true keeps controllers from moving the focus. `Window::pad_events` says what each button does otherwise. A browser
shows a controller only once something on it is pressed, and may do so only over `https` or on `localhost`.

A phone's controllers are heard too. On Android the button that goes back does all that the phone's own Back does.

## Sound

`guipui-sound` plays sounds from a file, or made up as samples from -1 to 1. Add it only if you need it. On Linux it takes the headers of ALSA to build (`libasound2-dev`).

```rust
let sounds = Sounds::new();
let coin = Clip::read(include_bytes!("coin.wav"));
sounds.play(&coin);
sounds.play_as(&coin, Manner { volume: 0.5, speed: 1.2, side: -0.3, ..Manner::default() });
let music = sounds.play_as(&tune, Manner { volume: 0.4, repeats: true, ..Manner::default() });
music.stop(2.0);
```

- Make one `Sounds` and keep it in your `App`: dropping it ends them all. Nothing is opened until something plays, and it's paused
  again after a few quiet seconds, so it doesn't keep a computer awake. A page goes on until `rest`.
- Opening stops a page for about a tenth of a second. Call `sounds.open()` in `App::opened`, so it isn't in the middle of a game.
- `Clip::read` takes a WAV, or an OGG with the feature `ogg`, and is silent with a line in the log for one it can't read. `Clip::try_read` gives the
  error. All of it is unpacked into memory, about 20 MB for a minute of music in two channels. On the web, read large ones with `handle.load`.
- `Clip::new(44_100, samples)` is one you make up, and `Clip::stereo` one with a left and a right.
- `sounds.stream(44_100, samples, manner)` takes any `Iterator<Item = f32>`, and asks it for samples as they're heard. It can't wait for a file or a lock.
- In `App::showing`, call `sounds.rest(!showing.seen)`, or a phone goes on playing in a pocket.
- An iPhone in silent mode silences it, and music from elsewhere goes on. That's right for a game. Where sound is what the
  application is for, as with music or a book read aloud, make it with `Sounds::for_media()`: it's heard in silent mode, and other
  music stops. [Going on once the phone is locked](mobile.md#playing-while-its-locked) takes a line more.
- A browser plays nothing until something on the page has been pressed.
- With nothing to play on, it's silent and says so in the log.
- In a test, `Sounds::unheard()` plays nothing, and `take` gives what would have been heard.

## Screen readers and AI

Screen readers work without any setup; [accessibility.md](accessibility.md) says what to tell them about elements of your own. To let
an AI use the application, see [mcp.md](mcp.md).

## Build for Linux on a Mac or Windows

`cargo build --target` isn't enough, because it needs Linux's own libraries. With Docker running, `scripts/build-linux.sh`
builds the sample apps for the kind of processor the computer has, and shows what a build needs.

## Build for the web

The same application runs in a browser, on WebGPU or else WebGL:

```sh
cargo install --git https://github.com/wizebin/guipui --tag v0.18.0 cargo-guipui
cargo guipui run web              # says where it is, as http://localhost:8000
cargo guipui build web --release  # makes the page, for any server of files
```

It needs `rustup target add wasm32-unknown-unknown` once, and gets the version of `wasm-bindgen` that the application was built with.

- What's in a folder called `web` beside `Cargo.toml` goes with the page, such as a `favicon.ico`. An `index.html` there is used in place of the usual one.
  It has to have this in it, where `{{made}}` becomes something new whenever the application changes, so that no browser runs an
  old one it kept. `{{name}}` becomes the application's name:

```html
<script type="module">
import start from "./app.js?{{made}}";
start({ module_or_path: "./app_bg.wasm?{{made}}" });
</script>
```

- A small application comes to 12 MB, and 6 MB built for size, which is 2.3 MB as it's sent with gzip and 1.7 MB with Brotli. Have
  what serves it compress it. `--release` builds with this if it's in `Cargo.toml`:

```toml
[profile.web]
inherits = "release"
opt-level = "s"
lto = true
codegen-units = 1
strip = "debuginfo"
```

- It draws in `<canvas id="guipui">` if the page has one, at the size the page gives it, or else fills the page. The canvas
  it makes itself stays as large as the screen when the window is made smaller, and only what's in sight is laid out and shown.
- A page can't use the system's fonts, so it gets Inter unless `Window::fonts` has others. `guipui_window::INTER` is there to give along
  with yours, first if it's what the interface is written in. Inter has the latin, greek and cyrillic letters: for any others, such as Hebrew or Chinese,
  give a font that has them, or they show as empty space.
- `run` returns at once, and the application goes on running.
- To find what's slow, `profile::start()` and `profile::report()` work there as well.
- To try WebGL where there's WebGPU, hide it before the page starts, with
  `Object.defineProperty(navigator, "gpu", { value: undefined })` in a script above the other.
- Use `web_time` in place of `std::time` for `Instant` and `SystemTime`, which panic in a browser. There are no threads, and
  files only as they're dropped or chosen. [`Store`](#keep-something-for-next-time) keeps things there as anywhere else.
- A page is one window: it has no tray, no menus of the system's, and `App::windows` isn't called.
- Copying needs `https` or `localhost`. Pasting text works with the browser's own Paste. `guipui_host::clipboard` isn't there:
  use `copy`, `copy_with` or `ui.clipboard()` to copy, which work as a key or button is pressed, and `on_paste` to hear what's pasted
  into an element of your own.
- A browser keeps some shortcuts to itself, such as Ctrl or Cmd with L, N, T and W, so give those another as well.
- Typing goes through an unseen text field of the page's, which is how a phone shows its keyboard and how letters are
  composed. `Window::page_typing` turns it off.

## Build it in GitHub Actions

Linux needs the packages listed in `.github/workflows/test.yml` to build a window.

## Change guipui and a project together

Clone guipui beside the project and add this to the project's `.cargo/config.toml`, which should be in its `.gitignore`:

```toml
[patch."https://github.com/wizebin/guipui"]
guipui = { path = "../guipui/crates/guipui" }
guipui-2d = { path = "../guipui/crates/guipui-2d" }
guipui-accesskit = { path = "../guipui/crates/guipui-accesskit" }
guipui-bevy-window = { path = "../guipui/bevy/guipui-bevy-window" }
guipui-bevy = { path = "../guipui/bevy/guipui-bevy" }
guipui-gpu = { path = "../guipui/crates/guipui-gpu" }
guipui-host = { path = "../guipui/crates/guipui-host" }
guipui-hotkeys = { path = "../guipui/crates/guipui-hotkeys" }
guipui-sound = { path = "../guipui/crates/guipui-sound" }
guipui-macros = { path = "../guipui/crates/guipui-macros" }
guipui-mcp = { path = "../guipui/crates/guipui-mcp" }
guipui-model = { path = "../guipui/crates/guipui-model" }
guipui-wgpu = { path = "../guipui/crates/guipui-wgpu" }
guipui-widgets = { path = "../guipui/crates/guipui-widgets" }
guipui-window = { path = "../guipui/crates/guipui-window" }
```

Cargo warns about the ones a project doesn't use; that's harmless. `Cargo.lock` changes while the override is there, so
before committing remove it and run `git checkout Cargo.lock`.

## Release a version of guipui

1. Run `cargo test --workspace` on a machine with a GPU. GitHub's have none, so its run skips the tests that compare
   what the GPU draws.
2. Run `scripts/set-version.sh <version>`, which changes it everywhere that people are told to install it, and commit.
3. `git tag v<version>`, then `git push origin main v<version>`. Never move a tag that's been pushed.

## Writing it like HTML

With `guipui-macros` among the dependencies, `rsx!` writes the same elements as tags. Each attribute is the method of that name, and
braces hold any Rust, including elements made with builders:

```rust
use guipui_macros::{component, rsx};

#[component]
fn counter(cx: &mut Cx) -> Element<Msg> {
    let count = cx.state("count", || 0i32);
    rsx! {
        <row gap=12 align={Align::Center}>
            <text font_size=22>{count.get()}</text>
            {button(&Theme::DARK, "More", Tone::Primary).on_press(count.update(|count| *count += 1))}
        </row>
    }
}
```

The tags are the elements in `guipui::element` and your own components. What an element is made with is an attribute too, as
in `<input value={name} />`, `<picture of={&it} />` and `<panel of={&screen}>`. A name alone passes `true`, or nothing to a method that takes nothing, as `clip` does.
`<my_component key={id} />` gives the component a key, as it does an element. A control from `guipui-widgets` goes in braces. Every page of the kitchen sink is written both ways.

## Words and other languages

The controls in `guipui-widgets` say a few things of their own, such as `Close` on a panel or `Find a command`. Provide a
`Words` around the interface, as for a `Theme`, to change any of them:

```rust
use guipui_widgets::words::Words;

view(&app).provide(Words { close: "Fermer".into(), close_named: "Fermer {}".into(), ..Words::default() })
```

## Switches for trying things out

These environment variables work in any application with a guipui window, without building it again:

| | |
| --- | --- |
| `GUIPUI_SCALE=2` | Draws at that scale, whatever the screen's. |
| `GUIPUI_FULLSCREEN=1` | Opens filling the screen. |
| `GUIPUI_SOFTWARE=1` | Draws on the CPU. |
| `GUIPUI_SHOT=<png>` | Saves a picture of what the window shows, once it has drawn for a moment. |
| `GUIPUI_PROFILE=<file>` | Saves where the time of the last few seconds went as the application closes. |
| `GUIPUI_HOME=<folder>` | Keeps its own files there, away from those really kept. |
| `GUIPUI_CHECK=1` | Compares each layout with one made from nothing, in a debug build, and stops where they differ. |
| `GUIPUI_LOG=debug` | Prints what game controllers send, and with `GUIPUI_SOFTWARE` how long each frame took. |

guipui reports its own problems, such as a missing font or two elements with one key, through the
[`log`](https://docs.rs/log) crate. With no logger set up, a window prints warnings and errors, on the web to the
browser's console. To have them elsewhere, set up a logger before calling `run`.

## A host of your own

Anything that can draw a display list can hold a guipui interface. `ui.display_list()` leaves pictures made by `painted` as places
to fill: `ui.render(..)` and the renderers in `guipui-wgpu` and `guipui-bevy` paint them. After handing `Ui` its events, draw when
`ui.needs_frame()` says so. When it doesn't, `ui.next_timer()` says in how many seconds it next will, and `ui.idle(seconds)`
tells it that they've passed. After the display list has been taken, `ui.caret_area()` is where to put an input method's window.

Send `Event::KeyChange` for each key beside the `Key` or `Text` it makes, `Event::Button` for every mouse button but the main one,
and `Event::LetGo` when the window loses the focus. The secondary button going down is sent as `Event::Secondary` too, after
its `Event::Button`.
