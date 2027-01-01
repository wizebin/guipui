# What changed

Any version may break the last. This says what to change for each, then what's new.

## 0.18.0

To change:

| Was | Is |
| --- | --- |
| `picture.set_shows([(other, place, part)])` | `picture.set_shows([Shows::flat(&other, place, part)])` |

New:

- **A `Panel` can be pressed on something round or bent**, as the glass of an old television or a ball, just where it's seen.
- **`Mesh::wrapped`** puts one picture over a surface of any shape.
- **`Bent`**, `Shows::bent` and `gpu.shows(..)` are for a renderer of your own that bends pictures.
- **Of two panels that cross or overlap in a 3D scene**, the nearer is pressed at each point.
- `Layout::panel_of` tells which panel something is on.
- The kitchen sink has an arcade, with a bulging screen and a ball that turns.

Fixed:

- An item that's dropped where nothing takes it, on a tilted panel, goes back from where it was let go of.
- A drag on a panel doesn't jump when the page is made again before the scene is next drawn.
- Something on a panel that's partly round the back, or past the edge of the scene, is pressed where it shows by `click_key` and `aim`.

## 0.17.0

To change:

| Was | Is |
| --- | --- |
| `guipui::paint::brought::Brought` | `guipui::paint::picture::Picture`. It can have a size of its own, with `sized` |
| `element::brought(&it)` | `element::picture(&it)`, which takes a `&Scene`, a `&Paper`, a `&Canvas` or a `&Panel` too |
| `draws::brought`, `scene::brought`, `guipui_model::element::brought` | `draws::picture`, `scene::picture`, `guipui_model::element::picture` |
| `ImageSource::Brought` | `ImageSource::Picture` |
| `ImageSource::Canvas` | `ImageSource::Picture`, and `Canvas::of(&picture)` for the canvas it may be |
| `canvas.picture()`, its pixels | `canvas.pixmap()` |
| `canvas.draw(..)` that gives its `pixels()` another size, which panics now | `Canvas::from(pixmap)`, which makes another |
| `viewport(id)` and its tag, `Viewport`, `App::viewports`, `Hooks::viewports`, `Windows::show_viewport` | `guipui_wgpu::draws::drawn_by(it)`, with an `it` that's `Draws`. There's nothing to register. One shown at two sizes is drawn at each |
| `VIEWPORT_FORMAT`, `guipui_2d::raw::FORMAT` | `guipui_wgpu::draws::FORMAT` |
| `Viewport::sharpness` | `Draws::sharpness` |
| `ViewportFrame` | `Gpu`, with the `device` and `queue`, and `Place`, with the rest |
| `frame.new_device`, and what was made for it | `gpu.shared(make)` |
| `frame.picture(id, ..)`, a portrait | `guipui_model::element::model(..)`, or an element of its own |
| `frame.seconds`, to move things on | `App::frame`, or `place.seconds` for what's shown in one size only |
| `gpu.follow(&it)` | `gpu.follow(it.changes())` |
| `gpu.shared(..)` with a `Stage`, for `draw` and `draw_scene` | `View::draw(gpu, place, ..)` and `Scene::draw(gpu, place)`, unless the `Stage` is for more than those |
| `guipui_model::picture::Picture`, a picture on a model | `guipui_model::cover::Cover` |
| `guipui_widgets::controls::panel(&theme)`, the box with an edge | `card(&theme)`. `element::panel(&screen)` is something else |
| `paint::Material`, for `.desktop_blur` | `BlurMaterial` |
| `renderer.draw_brought(..)` | `renderer.draw_pictures(..)` |
| `guipui_gpu::mesh::Picture`, and its `Brought` | `TextureKey`, and its `Picture` |
| `node.is_brought()` | `node.is_scene()` |

What's new:

- **Anything that makes a picture can be shown in the page, on a sprite or on a model.** See [the guide](guide.md#pictures).
- **`element::picture(&paper)`** shows a `Paper` in the interface. It's one picture, however many elements and scenes show it.
- **A `Canvas` is a picture**, so a scene can show it with `Sheet::shown(&canvas, ..)`. Only the part that was drawn on is sent to the GPU (but for Bevy), and a
  stroke on a large one costs a fraction of what it did. `canvas.write(x, y, &pixels)` puts pixels in place of its own, and `Canvas::from(pixmap)` begins with some.
- **A 3D model can wear a picture that changes**: `Cover::shown(&canvas, 512, 512)` is a canvas, a 2D scene or another model on a `Mesh`. With a `Stage` of
  your own, give it what `scene.worn(..)` says with `stage.wear(..)`.
- **A `Panel` is a part of the page that's shown on something in a scene**, as the screen of a computer in a 3D world. What's in `panel(&screen)` is pressed,
  dragged and scrolled where the scene shows it, and typed in, read aloud and tested as the rest of the page is. `gpu.places(..)` is for scenes that are
  drawn some other way. See [the guide](guide.md#panels).
- **What's sized, tilted or moved by a `transform` is used by its own measure.** A finger carries what it scrolls with it, scrollbars are held where they show, and menus,
  hints, selection handles and what a screen reader is told are where the element shows. `Pinch::moved` is in the element's own units, `Swipe::moved` in those of
  what it's in, and `TextLayout` has where it's `shown`.
- **A `Canvas` in the page** shows what was drawn on it since the interface was made, as by a scene in the same frame.
- **`place.frame`** is the same for everything drawn in one of the window's frames.
- **`<picture of={&it} />`** and **`<panel of={&screen}>`** in `rsx!`.

## 0.16.0

To change:

- `Manner` of `guipui-sound` has `repeats`. Put `..Manner::default()` in one that names every field.
- `Draws` has to be `Any`, which all that borrow nothing are. An `Interaction` of your own, for `display_list`, says what `scale` it's at, and has `parts`.
- `Action` in `guipui_window::held` is `Control`, and `Steps` is `Pace`. `guipui` has both of the old names for other things.
- `guipui_wgpu::draws::brought` takes something that's `PartialEq`. For one that shares its state, compare with `Arc::ptr_eq`.
- `DrawCommand::Text` has a `part`, `Fonts::place` is given one, and `MotionInput` has a `scale`. Put `None` for a part to have all of it.

What's new:

- **`changing`**, in `guipui_widgets::changing`, keeps what's leaving until what replaces it has settled, for tabs, steps and slides that fade,
  push or wipe. See [the guide](guide.md#one-thing-in-place-of-another).
- **`Transform::NONE`** with `moved`, `scaled`, `turned` and `faded` writes a motion in a line, and **`motion_sized`** gives it the element's size.
- **`between`** has an element grow from where another was laid out, as a picture from its thumbnail.
- **Elements in a scene**: `camera.show(corner, element)` has one go along with what a camera sees, `camera.motion()` a layer of them, and `camera.pin(place, label)` keeps a label at a
  place. See [the guide](guide.md#elements-in-a-scene).
- **Light** is a scene that multiplies what's under it, with shapes that are `.soft()`. See [the guide](guide.md#light).
- **`frame.follow(&number)`** has a `drawn` element drawn again for as long as an animated number moves.
- **`draws::drawn_by`** shows a value that draws itself with wgpu, and draws it again only for one that isn't equal. `Draws::drawn_from` says when it has to be drawn anyway.
- **`Sheet::shown`** has a sprite show another scene, a model or wgpu of your own. See [the guide](guide.md#a-picture-within-a-scene).
- **`Paper`** keeps what's drawn in it, and **`sheet.write`** changes a part of a sheet. See [the guide](guide.md#pictures-that-change).
- **`.motion_each`** moves each letter, word or line of a text by itself. See [the guide](guide.md#letters-and-words).
- **`Material`** draws a part of a scene with WGSL of your own. See [the guide](guide.md#when-it-isnt-enough).
- **`scene::icon`** shows a cell of a sheet in the interface.
- **Smooth sprites** that are turned have smooth edges.
- **A press** on a button that's under a light is no longer heard by the game as well.
- **`Clip::read`** in `guipui-sound` reads WAV, and OGG with the feature `ogg`, in one channel or two, and **`repeats`** plays one over and over. See
  [the guide](guide.md#sound).
- **Scenes** and whatever else brings its own drawing stay sharp where they're zoomed into.
- **Rows** of a list show what their effects changed as they appear, and not a frame later.

## 0.15.0

To change:

- An element that's told `.focusable(false)` before `on_press` can no longer be reached by Tab. Take it out where you meant it to be.
- `ImageSource`, and `Picture` of `guipui-gpu`, have `Brought` too, for a `match` on every kind. `Hooks` has `moves` and `frame`.
- A host of your own on `guipui-wgpu` calls `renderer.draw_brought(..)` before it draws, or what brings its own drawing isn't shown.

What's new:

- **`guipui-2d`** is for games, simulations and drawings of your own: sprites from sheets of pixel art, circles, boxes, lines and polygons with
  smooth edges, layers, and a camera, all on the GPU. `run_live` calls your `step` sixty times a second on every screen and draws
  behind the interface, and `drawn` is a part of an interface that draws itself. See [the guide](guide.md#making-a-game).
- **`Input`**, in `guipui_window::held`, says what's held and what was just pressed, by key, controller, mouse or finger. An `Action` is all there is to do
  one thing by.
- **`App::moves` and `App::frame`** are for what an application moves itself, before each frame. `Steps` makes steps of one length of it.
- **`guipui_wgpu::draws`** has an element bring what draws it with wgpu, with nothing to register. `guipui_model::element::model` shows a model that way.
- **Arrow keys and controllers** give nothing in the interface the focus while the application moves and nothing has it.
- **`.focusable(false)`** is heeded whether it comes before `on_press` or after.
- **`.keeps_drags(true)`** has a finger that begins on an element scroll and swipe nothing around it.
- **`ui.takes_keys()`** says whether keys are for the interface, and **`ui.claims_press(point)`** whether a press is, where a scene is shown in it.
- **`bench.hear(..)`** and **`bench.pads(..)`** have a test press keys and controllers as a window would.
- **`Point`** can be made of a pair, and has `+=`, `-=`, `unit` and `toward`. The feature `glam` makes it of a `Vec2` and back.
- **`bench.review_at([small, large])`** says what's wrong with how a page is laid out at each size: cut off, out of reach, overlapping, covered,
  too small for its words, without a name, or there at one size and not at another. `ui.review()` does it at the size it is, and
  `ui.in_view("key")` says whether something shows without scrolling. See [the guide](guide.md#looking-over-a-page).
- **`markdown`** in `guipui_widgets::markdown`, with the feature `markdown`, shows Markdown with the theme. `Language::named("rs")` finds a
  language by what a block of code calls it.

## 0.14.0

To change: the names and descriptions in `Field` and `Shape::Choice` are `Cow<'static, str>`. Put `.into()` after those you write out. `Command`'s
`arguments` are now read with `info().arguments`.

- **`command.takes(shape)`** says what a command takes when that isn't known until the application runs.
- **A wrong argument** from a client is refused before a person is asked about it, and not after they agree.

## 0.13.1

- **`guipui-mcp attach`** closes on a Mac once its client has gone, rather than when the application does.

## 0.13.0

- **`cell_style`** in `TableProps` gives a cell's words another colour or weight.
- **`on_type`** in `TableProps` hears what's typed on a cell, and `on_open` hears Enter where there's no `on_pick`.
- **`history.undo_with(..)`** and `redo_with` are for a history of what each step changed, rather than of the whole document.

## 0.12.1

- **Undo and redo** in a field with nothing to undo or redo are left to your commands, as after a `number_field` is dragged.
- **`history.end_run_at(&now)`** ends a run, and leaves no step if nothing is different after all, as when a drag is put back with Escape.

## 0.12.0

- **`cx.measured("name")`** gives a `Place` for one of a component's elements and how large that is, and renders the component again when it
  changes. A `line_chart` draws itself at a new width at once.
- **Views of the Mac's own**, such as a web page, for `native` elements, with `guipui_window::mac_view`. See [native](native.md#on-a-mac).
- **`ui.set_natives`** also takes the names a host has views for. What's in any other `native` element is shown. It can be
  called at any time.
- **`desktop_blur`** is in its place in a window with a `Zoom`.
- **`Ui::check()`** lays everything out from nothing in a test, and says how what's shown differs from that. `GUIPUI_CHECK=1` does it for every
  layout in a debug build.
- **Lists of uneven rows**: one that becomes empty no longer asks for its first row, and one with no height of its own is as long as its rows
  once they're known. One at its start stays there as empty rows come to have a height. A row kept out of
  view for the focus has the right place, and goes when the focus is gone from it.
- **A list as wide as its first row** follows that row wherever its width comes from, such as `Fill` in a row that scrolls.
- **The menu on text** closes once what it was on is gone or has become something else, and shows what can be done now.
- **A right click** that moves the focus no longer opens the menu of something else, or ends the application.
- **`guipui::history::History`** keeps the steps of a document to undo and redo, with a label for each, a drag as one, and limits.
- **`number_field`** is a number to type, step with the arrows, or change by dragging its name, finer with Shift.
- **A field hears the focus leave** before what was pressed acts, so a Save button saves what was just typed.
- **`.on_let_go(..)`** also comes after `on_submit`, and after `on_own_focus` as the focus leaves.
- **A screen reader's step** isn't kept from 0 to 1 on a control with no `range`.
- **`handle.load`** gives a `LoadError`, which says whether there's no such file or it couldn't be read.
- **Messages are `Clone + 'static`** wherever an `Element` or `Ui` is generic over them. Write `fn page<M: Clone + 'static>`.
- **`Renderer::draw`** of `guipui-wgpu` takes the target and a `Drawing { commands, fonts, width, height, scale, clear }`.
- **Large trees update faster**: what's out of view is passed over as it's drawn and pointed at, and only what changed is written again. With
  100,000 elements, a hover takes 0.3 ms where it took 15, and a scroll 5 where it took 32.
- **What floats** no longer fades or moves with a faded element it came from that has nothing in it.
- **Something turned** inside a clip with no area isn't drawn.
- **A scrollbar's thumb** is kept within the edge of what it scrolls.
- **Moving the caret** by a letter or a word through wrapped text read from right to left goes line by line to the end, and never goes round
  for ever. In a field too narrow for a letter, the caret is on the right line.

## 0.11.0

- **`Closing::System`** is a Mac logging out, restarting or shutting down, and refusing it stops that. Where you wrote `why == Closing::Quit`,
  write `why != Closing::Window`.
- **`closing` and `close_requested`** are heard when the system quits an application on a Mac. `closing` is also heard on `SIGTERM`, on a Mac and
  Linux.
- **`takes_focus: false`**: the pointer is followed over such a window while another application is in front, on a Mac.
- **JPEG, WebP and GIF** pictures are read with the `pictures` feature. `Pixmap::decode_png` and `load_png` are `decode` and `load`.
- **Laid out again when it has to be**: a list as wide as its rows, as they change, and everything, as a font is loaded.
- **What takes the focus as a dialog opens** is in view from its first frame.

## 0.10.0

- **`Window::kind` is gone.** For `Kind::Dock { .. }`, write `on_top: true, every_desktop: true, takes_focus: false`. To be over a Mac's Dock,
  set the level of the `NSWindow`.
- **A tab in a `dock` keeps its state** while it's hidden.
- **`.put_away(true)`** leaves an element out and keeps its state. `Style` has `put_away` too.
- On a Mac, a usual window hears the keyboard beside one that leaves the focus.

## 0.9.0

- **A key belongs to the component that writes it**, also when another is given the element to show. So a page with a key keeps its state
  as it moves from beside a sidebar to under a bar. Two elements that one component gives the same key now clash even if
  different components show them, and the log says so. In a row of a list, keys are as they were.
- **Dropped files have a place**: `.on_drop(|files, over| ..)` and `.on_files_over(|over| ..)` are given a `FilesOver`, as items dragged within
  the window are. Add `, _` to an `on_drop`, and make an `on_files_over(Msg::Over)` into `on_files_over(|over| Msg::Over(over.is_some()))`.
  It's told each time they move, and with None once they've gone.
- **Mac applications**: `cargo guipui add mac`, `run mac` and `build mac` put together a `.app` with its icon and files, and can sign and
  notarize it. [mac.md](mac.md) has all of it.
- **Bevy is apart from the rest**, in `bevy/` with a `Cargo.lock` of its own. By git nothing changes for you. By path, it's
  `bevy/guipui-bevy` and `bevy/guipui-bevy-window` now.
- **`kind: Kind::Dock { above: 1, over_full_screen: false }`** makes a window part of a Mac's desktop, as its Dock is. Showing and pressing
  it leaves the application that's in front there. It has the keyboard only while a field in it has the focus or a menu is
  open.
- **`passes_through: true`** on a `Window` gives what's behind it the presses, scrolling and dragged files that nothing in it takes.
- **`.desktop_blur(Material::Menu)`** blurs the desktop behind an element, on a Mac.
- **`.on_item_let_go(..)`** hears where something that's dragged was let go of, and whether anything took it.
- **`Display::free`** is what the menu bar and the Dock or taskbar leave of a screen. Add it where you make a `Display` yourself.
- **Pointing at a window** that isn't in front works on a Mac: what's hovered lights up, and files dragged over it say where they are.
- **`ui.is_open()`** says whether anything has `on_dismiss`, as an open menu does.
- `ui.claims(..)` is true everywhere while something with `on_dismiss` is open, as a press outside of it closes it.

## 0.8.0

- **Game controllers work on phones**, as they do elsewhere. For Android, run `cargo guipui update` in a project made earlier. Until
  then a stick can be taken for a finger.
- **A drag that's taken away** says so: `PointerEvent` has `cancelled`, with the `Up` that ends it. Add it where you make one yourself.
  `CellEvent` has it too, and a tab dragged in a `dock` stays where it was.
- **`bench.draw(seconds)`** draws an application's viewports in a test, and `bench.picture` has them in it from then on.
- **`Sounds::open`** opens the device ahead of the first sound, which is heard sooner for it. In a page that takes a tenth of a second.
- **`App::pads`** hears of a button that's pressed and let go of within one frame.
- **A `Stage` keeps the device and queue** it was made with. Leave them out of `draw`, `draw_scene`, `draw_among`, `prepare` and `make_ready`:
  `stage.draw_scene(frame.target, size, &scene)`.
- **More can be added without breaking you.** Match on `RawInput` with `..`, and make one in a test with `RawInput::key`, `button`, `wheel` or
  `touch`. A `match` on `RawTouch`, `Clock`, `Buzz`, `Frames`, `Lens`, `Shadows` or `Among` needs a `_`. `Lamp`, `Fog` and
  `Corner` have a `Default`, and `PointerEvent::new` is one to begin from in a test.
- **`RawInput::Key`** names the Command and Windows keys `MetaLeft` and `MetaRight` in `place`, as browsers do. They were `SuperLeft` and
  `SuperRight`.
- **`guipui_window::INTER`** is the font on every system. It was `web::INTER` and `phone::INTER`.
- **A path can't lead out of its folder**, in `handle.load` and for pictures. One that begins with `/`, or has a part that begins with a dot,
  isn't read.
- **`cargo guipui update`** says what a new project's build has that yours doesn't.
- The log says when a model's file has pictures on its surfaces, which aren't read.
- A page is laid out at the right size when a browser only pretends to have a sharper screen, as in tests with Playwright.

## 0.7.0

- A press exactly on the line between two cells of a table selects the one it lights up. It took the one before.
- **`guipui-model` draws scenes of many models** with `Stage::draw_scene`, each with a place, a pose and a tint, from a `Camera` that can be
  anywhere: [the guide](guide.md#3d-models) has more. A `Mesh` makes models in code, with pictures on them.
- A scene has a **sun, sky, lamps, fog and shadows** that fall on everything. A model can be outlined through walls, cut open, faded, or
  light up what's behind it, and shapes morph.
- **`Stage::new`** takes the queue as well: `Stage::new(device, queue, format)`. A `Pose` replaces the `Vec<Joint>`, which is its `joints`,
  and `Joint` is in `guipui_model::pose`.
- **Pictures given by a path** come from the folder `shipped` unless `Window::assets` names another, so they show on a phone and in a page.
- **`handle.load(path, then)`** gets a file that goes along with an application, from the folder `shipped` beside its `Cargo.toml`: on a desk, a
  phone or a page. A phone's project made earlier needs `ios/build-rust.sh` and `android/app/build.gradle.kts` made again to have it.
- **`Request::HoldPointer`** keeps the pointer where it is and has `App::raw` hear how far the mouse moves, as for looking round in a game.
- **`Window::frames`** and `Request::Frames` cap how many frames there are, or let go of the screen's pace.
- **`RawInput::Key`** has the key's `place` on the keyboard as well. Add `..` where you match on it. `RawInput` has `Moved` and `Held`, and
  `Request` has `HoldPointer`, `Frames`, `Zoom` and `SavePicture`, for those who match on all of them.
- **`Window::fullscreen`** and `Request::Fullscreen` hide a phone's clock and buttons, as for a game.
- **`Window::zoom`** and `Request::Zoom` make the whole interface larger or smaller, by as much as you say or to match the window it was
  designed for.
- **`RawInput::Touch`** has `App::raw` hear fingers too.
- **`Request::SavePicture`** saves what a window shows as a PNG, as for a script that checks how things look.
- **`frame.picture(id, width, height)`** is a texture for a `Viewport` to draw into that `image(id)` shows in the interface.
- **`Viewport::sharpness`** draws a scene with fewer pixels than the screen has, which keeps a phone quick and cool.
- **`ui.safe_area()`** is how much of each edge is behind a phone's clock, camera or buttons, for what's worked out beside the interface.
- A `Stage` works out a crowded scene quicker, and small models have simpler shadows and shapes far away too. A model's `wash` covers what
  it gives off as well as its colours.
- What a `Stage` draws over a see-through background is see-through there. It was black.

## 0.6.0

There's nothing to change, unless you match on every `Request`, which has `Buzz` as well, or use Bevy's audio, as below.

- What's dragged with `.drag_item(..)` is lifted, swings as it's carried, and goes back to its place if nothing takes it. Someone who
  asked for less movement sees it only follow.
- **`cx.safe_screen()`** is the size of what's clear of a phone's clock and camera, for an interface that fills the edges. `cx.screen()`
  has those in it there.
- **`.on_item_lifted(..)`** hears when it's picked up and let go of.
- **`guipui-sound`** plays sounds, short or endless. It's a crate of its own, for those who want it: [the guide](guide.md#sound) has more.
- **`Sounds::for_media()`** is for sound that's what an application is for, and is heard on an iPhone in silent mode or locked.
- **Chinese** is written on iPhones, and in Apple's own font on both iPhones and Macs. Most simplified characters were missing there.
- **`Request::Buzz(..)`** lets a finger feel something on a phone.
- **`cargo guipui run web`** and `build web` make a page of an application and show it.
- **`Store`** keeps words from one time to the next, the same way on a desk, a phone and the web. `GUIPUI_HOME` has an application keep
  its files in another folder.
- On Android, the first thing to fade in no longer holds up a few frames.
- [Making a game](guide.md#making-a-game) is a new part of the guide, and [testing](guide.md#a-larger-one) and the web have more in theirs.
- An iPhone's project links whatever the Rust in it uses of the system, so any crate can be added. A project made earlier links six
  frameworks and no more. To have it do the same, copy the end of a new one's `ios/build-rust.sh` and the `OTHER_LDFLAGS` of its
  `App.xcconfig`. `guipui-sound` needs it.
- `cargo guipui run android` starts an application whose id was changed after its project was made.
- `guipui-bevy-window` no longer brings Bevy's audio. If you use it, add `bevy_audio` to your own `bevy`.

## 0.5.0

`group::Edge` is now `AtEdge`, as there was another `Edge`. Otherwise there's nothing to change, unless you fill in every field of
`Window`, `TextMenu`, `InputContent` or `MotionInput`, or match on every `Anchor`, `Blend` or `Request`. They have more than they had.

- **iPhones and Android**: an application runs on both, and `cargo guipui` makes, runs and builds it. [mobile.md](mobile.md) has all of it.
- **`cargo guipui update`** renews guipui's own files in a phone's project, and **`cargo guipui doctor`** says what's missing to build for one.
- **`pages`** has pages follow a finger from one to the next, with tabs and marks of your own.
- **`fade_edges`** fades what scrolls under a phone's clock.
- **`.keyboard(Keyboard::Number)`** and others choose what a phone's keyboard has.
- `Window::extra_fonts` adds fonts for icons and leaves the interface's own. `Window::clock` and `Request::Clock` make a phone's clock
  black or white.
- An iPhone Duo's clock counts as being at the side while the phone is open, as it does folded, so pages begin near the top.
- The choices of `segmented` share the room it's given, and go on to another line rather than be cut short. A `switch` with no words has
  no gap for them.
- `cargo guipui run android --release` works before there's a key to sign with. In a project made earlier, copy the `release` lines of
  a new one's `app/build.gradle.kts`.
- A `wrap` is only as wide as what's in it, even if some of that has `.expand(..)`, as a `row` is.
- `MotionInput::size` is how large the element is.
- **`folder::own_folder`** is where an application can keep its files, on every system but the web.
- **Edges of the screen**: `Window::fills_edges`, `cx.safe_area()`, and `safe_area` and `safe_edges` in `guipui-widgets`.
- **`Handle::call`** has an application's own Swift or Kotlin do something and brings back the answer, and **`Handle::on_told`** is told what
  they have to say. `Bench::called`, `Bench::answer` and `Bench::tell` stand in for them in a test.
- **`native`** gives room to a view of the phone's own, such as a page of the web, a map or a camera, which moves, scrolls and types along
  with the rest. [native.md](native.md#views-of-the-systems-own) has how it's made.
- **Scrolling** by finger glides about as far as Apple's own does, keeps the speed a flick had, and stops when the finger did. It moves in
  even steps, 120 times a second on an iPhone that can, and goes on while a view of the phone's own scrolls.
- **A finger held in a field** carries the cursor with it, a letter at a time, under a magnifier. Lifted where it was, it picks the word.
- **Sliding on an iPhone's space bar** moves the cursor through the lines as they're drawn.
- **Long code** scrolls at the same speed however many lines it has.
- **A phone's own fonts** write code, emoji and whatever else the one guipui brings can't, and `MONOSPACE` names the phone's.
- **`Blend::Erase`** takes away what's behind instead of drawing on it.
- **`bars`** puts a title, buttons and tabs around a page, or beside it in the strip an iPhone Duo has its clock in.
- **`BarItem::marked`** puts a dot on a button or a tab, for something that waits there.
- **`.verbatim()`** keeps a phone's keyboard from correcting or learning what's typed in a field.
- **`cx.whole_screen()`** is all that's known of the screen, with where the clock is and how tall the keyboard is. A `Screen` can be
  provided to what's inside something.
- **The menu of text** is a short bar for a finger, clear of what's selected. One of your own is told of that by `TextMenu::around`.
- **Dialogs and toasts** of an application that fills the edges are in the middle and clear of the edges, and dim all of the screen.
- **`Float::around`** puts something above a part of the window, or below it.
- **Hints** go once what they're about is pressed, and never show for what's in a menu that came from it.
- **A border that's partly clear** shows the background of its own element through it, not what's behind that.
- **`Request::Background`** changes what's behind the interface.
- **For a host of your own**: `Ui::set_safe_area`, `Ui::set_keyboard`, `Ui::set_fills_edges` and `Ui::set_natives`.

## 0.4.1

Nothing to change. In 0.4.0 a page in a browser forgot the address it was opened at and showed its first page. It now opens where the
address says, also when it's loaded again.

## 0.4.0

### What to change

- **`expected Arc<str>, found &str`**: names of widgets, such as `SelectProps::name` and `TreeProps::name`, can be made while the
  application runs. Write `"colour".into()`.
- **`expected f64, found f32`**: how far something is scrolled is in `f64`, so that a list of many millions of rows is exact. That's
  `ScrollInfo`, `Ui::scroll_to`, `Tracks` and `Ui::scroll_offset`.
- **`table`** is new throughout. Begin with `TableProps::new(name, columns, rows, cells)`, and `Column::new(title, width)`.
- **`tree`** knows its lines by their names and not their places: `files-src-main.rs`, not `files-0-2`. Give a branch a `.key(..)` where two
  beside each other have one name. `opened` is now `starts_open`, `Move` is `BranchMoved`, and `on_move` is a plain `Callback`, without `Some(..)`.
- **`CodeEditorProps::on_submit`** is a plain `Callback` too, and `Callback::Nothing` is for none.
- **Props** of every widget have a `new` with what they need. Write `SelectProps { width: 120.0, ..SelectProps::new(..) }`, and later versions can
  add to them without breaking yours.
- **Structs with new fields**: `Options`, `Words` and `TextContent`, for whoever fills in every field. End with
  `..Options::default()`, and so on. `Branch` has a `key` and `TreeProps` has more: use `Branch::leaf`, `Branch::holding` and `TreeProps::new`.
- **For a renderer of your own**: there's a new `DrawCommand::Strokes`, and `PushTransform` says whether it's `still`.
- **For a host of your own**: send `Event::Notch` in place of `Event::Scroll` for a wheel that turns by notches, and fill in the new `Hooks`.

### What behaves differently

- `.on_scroll(..)` that returns `None` leaves the wheel to what it's in, and one around a list hears what the list doesn't use.
- A wheel turned with Shift held goes sideways. Take out any code of your own that turned it.
- A handler that returns a pair of `None`s is as one that returns `None`. `Action::Heard` does nothing and says it was heard.
- Arrows pressed in a menu or a dialog aren't told to an `.on_nav(..)` around what opened it.
- `.absolute()` without a size is as big as what's in it, and no longer as big as its parent.
- What you put on a component joins what it does itself, where it used to take its place. The guide has which.
- An `on_item_drop` or `on_item_over` that returns `None` leaves the item to what's around it.
- A button in a cell of a `grid` or `list` keeps its presses from `.on_cells(..)`.
- A `Bench` has the window's scrollbars, hints and options.
- A finger held still on something with `.on_context(..)` opens its menu, as do Shift and F10 or a keyboard's menu key.
- `ui.focus_key`, `scroll_to` and the like in `update` find what `update` is about to show.
- A floating element that's empty, such as `toasts` with none to show, no longer takes presses.

### What's new

- **Drawing**: `strokes` for lines and curves on the GPU, `line_chart`, and `plane` for boards and maps that move and zoom. Text and pictures
  stay sharp under a `transform` that makes them bigger. Faded and rounded parts take half the time.
- **Tables and lists**: selecting, sorting, moving and editing in `table`, `.on_cells(..)`, `.on_scrolled(..)`, `scrollbar`, `reorder` for rows to put in order,
  trees of any length, and scrolling that speeds up the longer something is held at an edge.
- **Grids**: `.headings(1)`, `Tracks::led(..)` for first rows of other sizes, and `ui.scroll_of_axis(..)` and `scroll_to_axis(..)` for sideways.
- **Trees** can be opened and closed from outside with `open` and `on_open`.
- **Controls**: `date_picker`, `menu_button`, `text_area`, more icons, and `.on_let_go(..)` for one step of undo from a drag of a slider.
- **Text**: `.no_wrap()`, `.even_digits()`, `.font_feature(..)`, `.selection_column(..)`, and exact widths from `ui.measure().width(..)`.
- **Handlers** can do `focus_key`, `scroll_to_row`, `scroll_to_cell`, `bring_into_view` and `copy_with`, and `update` has `ui.clipboard()`.
- **Windows**: `App::resized` is told the size before the first frame, and `App::showing` when the window is hidden, covered or left.
- **Tests**: `Bench` answers file dialogs, has every window of the application and can use the window's own fonts, and `ui.hover_key` points
  at something.
