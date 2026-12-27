# SVG editor

Draws and edits SVG files. What you don't touch is saved back exactly as it was written: unknown elements, comments,
definitions, style sheets and number formatting included.

![Editing the points of a path](shots/points.png)

## Run it

From `examples/`:

    cargo run --release -p svg-editor -- svg-editor/samples/harbour.svg

The file is optional. Drop SVG files on the window to bring them into the drawing.

Tests are `cargo test -p svg-editor`. Set `SVG_EDITOR_SHOTS` to a folder to save pictures of the main states. The drag
measurement is `cargo test --release -p svg-editor speed -- --ignored --nocapture`.

## In a browser

From the root of the repo, `scripts/build-web.sh svg-editor` makes a page of it, which starts with `samples/harbour.svg`.
Files are opened by dropping or choosing them, and saving downloads. Copying stays within the page, text is shown in Inter
whatever its font, and an AI can't connect.

## Let an AI draw

Give an MCP client the command `svg-editor --mcp`. It opens the editor and can then add, change, group and describe
shapes beside you, each as one step you can undo. The status bar says when one is connected. For example:

    add_triangle { "position": { "x": 300, "y": 330 }, "layer": "back", "description": "A pine", "parent_group": 7 }

`src/app/assistant.rs` has all the commands. None of them open or save files, and an AI can't throw away unsaved work.

## The canvas

The canvas has no edges. The thin outline is the drawing's page, which is what other programs show of the file, and
**File > Page size…** changes it. **View > Show grid** turns the grid off. Its lines are 1, 10 or 100 units apart, and so
on, whichever suits the zoom.

## Shortcuts

Command on macOS, Control elsewhere. The menus list the rest.

| Keys | |
| --- | --- |
| V, A, D, H | Select, edit points, aim gradient, pan |
| R, E, L, T, G, S | Rectangle, ellipse, line, triangle, polygon, star |
| P, B | Pen, freehand |
| Command and scroll | Zoom at the pointer |
| Space and drag, middle drag, scroll | Pan |
| Shift while dragging | Square, equal or held to an angle |
| Alt while dragging | Copy what's moved, or draw and resize from the middle |
| Command while dragging | Don't snap |
| Arrows, with Shift | Move by 1, by 10 |
| Command G, Shift Command G | Group, ungroup |
| Shift Command M | Mask with the top shape |
| Command E | Save the selection as its own file |
| Double click | Go into a group, edit a shape's points, or add a point to an edge |

## Layout

`src/operate` holds every change that can be made to a drawing as a plain function: explicit targets, new ids or a
reason back, nothing about the selection or the mouse. `Editor::perform` makes several of them one undo step, and
`Editor::outline` lists what's in the drawing. `src/app` is what the user is doing and `src/view` how it looks.

## Known limits

- Text can be moved, painted and masked, but not written or edited.
- Files and web addresses a drawing points to are never loaded. Pictures inside the file are shown.
- Clicking ignores clip paths and masks, so a hidden part of a shape can still be picked.
- Style sheets of an imported file keep their classes apart from the drawing's, but rules for whole element types
  apply to everything.
- While several shapes from different layers are dragged they're shown together, and go back in order on letting go.
- Resizing a shape keeps its outline's width. Resizing a group scales it.
- With several shapes selected, the panel shows the paint of the first.
