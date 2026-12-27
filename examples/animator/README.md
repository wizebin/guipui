# Animator

A small app for drawing animations frame by frame.

![The main window](shots/main.png)

- Pen, eraser, fill, colour picker and hand. The pen has size, opacity and smoothing.
- Layers: add, remove, reorder, rename, hide, lock and fade.
- Onion skin: up to 8 frames before (red) and after (blue), with adjustable strength.
- A timeline with thumbnails: add, duplicate, delete, drag, hold, copy and paste one or many frames.
- Play, loop and scrub at 1 to 60 frames a second.
- Exports `.mp4`, `.mov` and `.gif`, in the background, with progress and a way to stop.
- Saves to `.flipbook`, which keeps everything. See [FORMAT.md](FORMAT.md).

## Running it

From `examples/`:

    cargo run --release -p animator
    cargo test -p animator

Use `--release`: drawing works on every pixel, and is slow without it. A file to open can follow `--`, or be dropped on
the window.

    ANIMATOR_SHOT=<folder> cargo test -p animator it_draws
    cargo test --release -p animator how_long -- --ignored --nocapture

The first saves pictures of the window. The second measures how long drawing takes, and needs a GPU.

## In a browser

From the root of the repo, `scripts/build-web.sh animator` makes a page of it, which starts with a small animation playing.
Files are opened by dropping or choosing them, and saving downloads. It exports GIFs but not video, which needs the
system's encoder.

## Shortcuts

Cmd is Ctrl away from macOS.

| Keys | |
| --- | --- |
| B, E, G, I, H | Pen, eraser, fill, colour picker, hand |
| `[` `]` | Smaller or larger pen |
| Hold Space, or middle button | Move the view |
| Cmd+scroll, `+`, `-` | Zoom |
| 0, 1 | Fit the window, full size |
| P, L, O | Play, loop, onion skin |
| Left, Right, or `,` and `.` | Previous and next frame |
| Home, End | First and last frame |
| Shift+`,` Shift+`.` | Hold the frame shorter or longer |
| Alt+Left, Alt+Right | Move the frame |
| N, Cmd+D | Add a frame, duplicate frames |
| Shift+click | Pick several frames |
| Cmd+C, Cmd+X, Cmd+V | Copy, cut and paste frames |
| Backspace, Shift+Backspace | Clear the drawing, delete frames |
| Cmd+Z, Cmd+Shift+Z | Undo, redo |
| Cmd+N, Cmd+O, Cmd+S, Cmd+Shift+S, Cmd+E | New, open, save, save as, export |

## How video is made

Video is H.264, since it plays nearly everywhere, made by the encoder that comes with the system:

- **macOS:** AVFoundation, for `.mp4` and `.mov`.
- **Windows:** Media Foundation, for `.mp4`. It has no `.mov` writer, so that needs `ffmpeg`.
- **Linux:** an installed `ffmpeg`.

Nobody has to install anything for the usual case, and nothing here carries an H.264 encoder: x264 is GPL, and Cisco's
patent cover for `openh264` is for the binaries it hands out, not for one built from source. `ffmpeg` is only ever run
as a separate program, and tried if the system's encoder won't start.

H.264 wants even sizes, so an odd canvas gains a row or column that repeats its edge. Exports are written to a
temporary folder beside the chosen place and moved there once whole.

## Known limits

- The Windows encoder compiles but has never been run.
- Colours in a GIF are exact up to 255 in a frame (256 on solid paper), and approximate beyond. See-through paper only
  applies to GIFs, whose pixels are either solid or clear.
- GIF times are in hundredths of a second, so single frames can be out by half of one. The whole stays in time. Most
  viewers slow down GIFs above 50 frames a second.
- No pen pressure, sound, selections or moving of drawings.
- Copied frames stay in the app.
- There's no autosave. Closing with unsaved changes asks first.
- Drawing needs a pointer. Everything else works from the keyboard, except picking several frames.
