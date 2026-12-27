# Screenshot

A screenshot and GIF maker that lives in the menu bar or taskbar, built with guipui.

![The panel under its icon](shots/panel.png)

- Takes an area, a window, one display, or every display in one picture, at each display's full density.
- Waits 3, 5 or 10 seconds first if you like, with a countdown you can skip or cancel.
- Records an area as a GIF at 10, 15, 20 or 30 frames a second, for up to 10 seconds to 2 minutes.
- Shows the last capture and the four before it, copies a picture, and shows a file in its folder.
- Starts from any application with a shortcut you can change.
- Saves where the system saves its own screenshots, or in a folder you pick.

## Run it

From `examples/`:

```sh
cargo run --release -p screenshot
```

Press the icon to open the panel. macOS asks for permission to record the screen before the first capture: press
"Ask macOS" in the panel, turn the app on in System Settings, then quit and open it again. Started from a terminal, it's
the terminal that needs the permission.

To try it on a made-up desktop, with no permission and nothing kept outside one folder:

```sh
SCREENSHOT_DEMO=$(mktemp -d) cargo run --release -p screenshot
```

`SCREENSHOT_OPEN=1` opens the panel at once.

![Choosing an area](shots/area.png)

## Keys from any application

| macOS | Windows | Does |
| --- | --- | --- |
| ⌥⇧⌘A | Ctrl+Alt+Shift+A | Take an area |
| ⌥⇧⌘W | Ctrl+Alt+Shift+W | Take a window |
| ⌥⇧⌘E | Ctrl+Alt+Shift+E | Take everything |
| ⌥⇧⌘G | Ctrl+Alt+Shift+G | Record a GIF |

Any of them stops a recording, or gives up while you're choosing. The keyboard button in the panel changes them, and says
when another application already has one.

## Keys while choosing an area

| Key | Does |
| --- | --- |
| Arrows | Move the area by one pixel, or start one in the middle |
| Shift and arrows | Move by ten |
| Alt and arrows | Move the right or bottom edge |
| Tab to an edge, then arrows | Move that edge |
| Enter | Take the picture or start recording |
| Escape | Go back |

## How it's put together

`app.rs` holds the state, answers messages and returns what should be done; it has no window, thread or file in it.
`shell.rs` does those things, and moves the main window between being the panel and the recording bar, and opens an overlay on every display.
`capture/` is where pictures come from: `screen.rs` is the real screen and `fake.rs` the made-up desktop the tests use.

## Limits

- An area is on one display, and can't stretch over two. Nothing outlines it while it's being recorded.
- The overlay hides the menu bar and Dock on macOS while you choose. They're back for the picture.
- The recording bar is kept out of the picture by being put beside the area. With no room on any display it isn't shown:
  the menu bar icon shows the time and stops the recording when pressed.
- GIF colours aren't dithered, so smooth gradients can show bands.
- Choosing an area needs a GPU, for a window that can be seen through.
- On Linux it only shows the made-up desktop, in a window with no icon.
