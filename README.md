<img src="site/logo.svg" alt="" width="96">

# guipui

A user interface library for applications and games in Rust. The name is short for good user interface, proper user
interface.

See it running at [guipui.com](https://guipui.com).

![A drawing of disk space made with guipui](examples/disk-space/shots/dark.png)

- **One way to write it, everywhere.** macOS, Windows, Linux, a browser, iPhones and Android, or inside a Bevy game.
- **An interface is plain data.** `view(&state)` gives back elements and handlers give back messages, so tests press buttons
  and read the screen without a window.
- **It draws only when something changes**, and an idle window uses almost no CPU.
- **The hard parts are in it**: text in any script, several cursors, input methods, screen readers, controllers, touch, long
  lists, floating menus, drag and drop, native menus and file dialogs.
- **The fun parts too**: shaders on any element, blurred glass, controls on the faces of a 3D cube, animated models.
- **An AI can use the application**, if the person at the screen allows it, through the same names a screen reader uses.

## Before you use it

guipui is built for its author's own projects and shared in case it's useful. It's under the MIT license, with no
warranty and no support. Versions don't follow semver: anything can change in any of them. Pin a tag, and if you need it
to stay as it is, fork it.

It's young, and some things aren't there:

- iPhones and Android are new, and have mostly been tried in simulators. Files can't be chosen there yet.
- Pens, controllers, screen readers and Safari have had far less use than a mouse and keyboard in Chrome or a window.
- On Linux and in a browser, files can be dropped on a window but not dragged out of it.
- It's a few hundred crates, mostly for text and the GPU, and a first build takes a minute or so.

## Using it

It needs Rust 1.92 or later, and on Linux the headers of `libudev` for controllers. Without them, turn off the
`controllers` feature of `guipui-window`.

It isn't on crates.io yet, so cargo gets it from here:

```sh
cargo add --git https://github.com/wizebin/guipui --tag v0.8.0 guipui guipui-macros guipui-widgets guipui-window
```

```rust
use guipui::element::{Element, column, text};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::Theme;
use guipui_window::{RunError, Window, run};

#[derive(Clone)]
struct Pressed;

fn view(presses: u32) -> Element<Pressed> {
    let theme = Theme::DARK;
    column()
        .pad(24)
        .gap(12)
        .child(text(format!("Pressed {presses} times")).color(theme.text))
        .child(button(&theme, "Press me", Tone::Primary).on_press(Pressed))
}

fn main() -> Result<(), RunError> {
    let mut presses = 0;
    run(Window::default(), view(presses), move |ui, _pressed| {
        presses += 1;
        ui.set_root(view(presses));
    })
}
```

## Where to look

| | |
| --- | --- |
| [The guide](docs/guide.md) | Starting a project, a larger example step by step, testing, and building it for each system. |
| [What there is](docs/reference.md) | How it works, and every feature a part at a time. |
| [The kitchen sink](examples/kitchen-sink) | Everything on show, with the code beside it, and a "How do I..." table. |
| [What changed](docs/changes.md) | What to change for a new version, and what it adds. |
| [On a phone](docs/mobile.md) | iPhones and Android: beginning, the edges of the screen, the keyboard, links, and giving it to others. |
| [Swift and Kotlin](docs/native.md) | Calling them from Rust, libraries made for the phone, permissions, and views such as maps and cameras. |
| [Accessibility](docs/accessibility.md) | Screen readers, and a checklist for elements of your own. |
| [AI clients](docs/mcp.md) | Letting an AI read and use an application, and what it can't do. |

`examples` also has a contacts list to learn from, a phone application that calls Swift and Kotlin, a byte explorer for files of any size, an SVG editor, an animator, a disk space viewer and a screenshot tool.

## Crates

| Crate | What it is |
| --- | --- |
| `crates/guipui` | Elements, components with local state, layout, retained interaction state, input routing, focus and navigation, scrolling, animation, display list, CPU rasterizer, text (`cosmic-text`), SVG (`resvg`). No Bevy. |
| `crates/guipui-macros` | `rsx!`, `#[component]`, and `#[derive(Typed)]` for what commands take. |
| `crates/guipui-widgets` | Themed controls built on `guipui`: button, field, checkbox, switch, slider, tabs, select, combo, menu, popup, dialog, panel, tree, table, line chart, boards and maps that zoom, command palette, menu bar, shortcut settings, panels to dock, a code editor and an editor for styled text. Each works from a pointer, a keyboard or a controller. |
| `crates/guipui-host` | What both window hosts do the same way: which keys steer focus, how a held direction repeats, the system clipboard, which of the machine's fonts to use. |
| `bevy/guipui-bevy-window` | A window with a guipui interface in it and nothing else: `run(window, root, on_message)`. Feeds it mouse, touch, keyboard and controller, the system clipboard and cursor, and draws only on change. |
| `crates/guipui-gpu` | What every GPU renderer shares: display lists turned into batches of vertices, and the atlas glyphs and small pictures are packed into. No engine, no graphics API. |
| `crates/guipui-wgpu` | A renderer on wgpu alone: `Renderer::draw(commands, fonts, target, ..)` in one pass, or `draw_to_pixmap` for pictures. Uses the same shader file as the Bevy renderer and is held to the CPU reference by its own parity tests. `guipui-window` gives it a window. |
| `crates/guipui-window` | A window with a guipui interface in it on winit and `guipui-wgpu`, with no engine: the same `run(window, root, on_message)` as `guipui-bevy-window`, the same devices, clipboard, cursors and drawing only on change. With `software` set on the `Window` (or `GUIPUI_SOFTWARE`), or on a machine with no GPU, it draws with the CPU rasterizer and shows the result through softbuffer. The `tray` feature adds an icon in the menu bar, taskbar or panel. It runs in a browser too. `run_app` takes an `App`, with a method for each thing it might want to hear of, and gives it a `Handle` for sending it messages from any thread. `run_hooked` does the same with closures. |
| `crates/guipui-accesskit` | Hands an interface to screen readers through AccessKit. Both window hosts use it already. |
| `crates/guipui-model` | 3D scenes in a `viewport`, for games and the like: models from GLB files or made in code, animated, with light, shadows and fog. Only applications that depend on it get it. |
| `crates/guipui-hotkeys` | Shortcuts that work whatever application is in front, on macOS, Windows and Linux with X11. Only applications that depend on it get it. |
| `crates/guipui-sound` | Plays short sounds, and music made as it's heard, on every system and in a browser. It needs nothing else of guipui, so any application can use it. Only applications that depend on it get it, and on Linux they need the headers of ALSA. |
| `crates/cargo-guipui` | `cargo guipui`: makes a project for iPhones, Android, the web and a Mac's `.app`, and runs and builds it there. |
| `crates/guipui-mcp` | Lets an AI client read and use an application over MCP, when the application allows it. |
| `bevy/guipui-bevy` | Draws surfaces with a `Material2d` into the window or an image, adapts Bevy input, and (feature `world`) puts surfaces in the 3D scene as panels or billboards. |

## License

guipui is under the [MIT license](LICENSE), and [CONTRIBUTING.md](CONTRIBUTING.md) is for working on it. The fonts are
under the SIL Open Font License, which is beside each: Inter in `guipui-window`, JetBrains Mono and Noto Sans Hebrew in
the kitchen sink, JetBrains Mono in the byte explorer, and two that only tests use.
