# What there is

How guipui works and everything it can do, a part at a time. [The guide](guide.md) is the place to start.

## Model

- `fn view(model) -> Element<M>` builds a tree whenever the app's state changes. Elements are plain data.
- `Ui<M>` keeps a retained tree (`tree.rs`): one node per element, with what it measured and where it was placed.
  A new element tree is reconciled into it, so only what changed is measured and placed again; a component whose
  props and state are unchanged isn't visited; one component's state change renders that component alone; and
  scrolling lays nothing out, since nodes keep positions relative to their parents. Everything else reads a flat
  snapshot of the tree (`layout.rs`) in paint order.
- It also keeps what the app shouldn't have to: scroll offsets and momentum, focus, hover, presses, animation ages,
  and component state. All of it is keyed by node identity, which is a keyed node's key under its nearest keyed
  ancestor, component or list, or an unkeyed node's index under its parent, so it survives rebuilds and unkeyed
  wrappers changing. Two components can use the same keys. Two elements with one key in the same place each still work,
  and the log says so, but if one goes the other may take over what it remembered. A child given as `None` holds its
  place, so the children after it keep their identities whether it's there or not.
- `ui.handle(event)` returns the messages raised and whether the event was consumed. Unconsumed pointer events belong
  to whatever is underneath, like the 3D scene behind a HUD.
- `ui.tick(seconds)` advances momentum, animation and timers, and returns messages from `on_appear` timers and `on_rest`.
- `ui.needs_frame()` is false when nothing has changed since the display list was last taken and nothing is moving
  or waiting on the clock, so a host can stop drawing. A motion says it has come to rest by returning
  `transform.settled()`.
- `cx.preferences()` and `ui.preferences()` say whether the system is set to dark colours, less movement or more
  contrast. `guipui-window` keeps them up to date; another host calls `ui.set_preferences(..)`. With less movement asked
  for, a motion that comes to rest by its `age` starts at rest, and an `Animated` is at the end of each step at once.

### Components

`component(render, props)` (or `#[component]`) renders lazily and again only when its props change or its state does.
`cx.state("name", || initial)` gives a `State<T>`; `state.set(..)`, `state.update(..)` and `state.toggle()` are updates
that handlers take in place of a message (`on_press={expanded.toggle()}`). State is keyed by owner and name, not call
order, so there are no rules about where it can be read. App state still flows down as props; local state is for
things the app doesn't care about. State belongs to one kind of component: a different one taking its place starts
afresh.

Also on `cx`:

- `cx.context::<T>()` reads the nearest value an enclosing element handed down with `.provide(value)`, such as a
  theme. A component that read one renders again when a different value is provided, even through components
  between that didn't render.
- `cx.effect("name", deps, |effects| ..)` runs once the UI is up to date, the first time and whenever `deps`
  changes. Inside, `effects.after(seconds, task)` sets a timer on the UI's clock, `effects.apply(update)` changes
  state, and `effects.cleanup(|| ..)` registers what to undo; timers and cleanups are dealt with when the effect runs
  again or the component leaves.
- `cx.memo("name", deps, || value)` works a value out again only when `deps` changes.
- `ui.proxy()` gives a `Send` handle that applies state updates from other threads; `ui.set_waker` tells the host
  when one arrives.

### Handlers

A handler takes any of:

- a message, `on_press(Msg::Start)`, which comes back from `ui.handle` as a value tests can assert on;
- a closure that works the message out when it happens, `on_press(move || Msg::Pick(index))`;
- a state update, `on_press(open.toggle())`, applied inside the UI;
- a side effect, `on_press(out.emit(Event::Saved))`, where `out` is an `Emitter<T>`, a cloneable sink that compares by
  identity so it can sit in props. `Emitter::from(sender)` wraps an mpsc channel; `out.send(value)` sends at once,
  as from inside a state update.

A pair does both, `on_press((open.set(false), Msg::Picked(index)))`, and an `Option` may do nothing.

Beyond `on_press`: `on_hover(|over| ..)` and `on_focus(|focused| ..)` hear the pointer or focus come to the element
or anything inside it and leave again; `on_pointer(|event| ..)` follows a pointer from its press on the element to
its release wherever it strays, with its position in the element's own space, how hard it presses and how many
clicks it makes, for anything dragged; `on_let_go(action)` hears that end, or something changed at once by a key, by what's typed being taken, or by an assistive tool, for one step
of undo with a `guipui::history::History`; `drag_item(name)` and `on_item_drop(|over| ..)` are for dragging one element to another;
`on_pinch(|pinch| ..)` hears two fingers spread; `on_swipe(SwipeWay::Sideways, |swipe| ..)` hears a drag one way, and shares it
with what scrolls; `on_button(PointerButton::Middle, |event| ..)` does the same for another
button; `on_double_press(action)` hears the second press of two; `on_cells(|event| ..)` hears presses and drags over the cells of a
`list` or `grid`; `on_context(|at| ..)` hears a right click, a finger held still, or a keyboard's or controller's menu button; and
`shortcut(Shortcut::new(Key::Character('s')).control(), action)` binds a key that works while the element is on
screen. Keys and typed text go to the focused element, then outward through everything it's inside, then to
shortcuts. Hosts send `Event::Modifiers` as modifier keys change. `on_key_change(|change| ..)` is for keys that are
held, as in a game: it hears each go down once and come up again, and `ui.is_held(key)` asks.

`element.map(Msg::Calculator)` turns a component's own message type into its parent's, so components need not know
the app's message type. A closure can hold something to go with it: `.map(move |told| Msg::Panel(place, told))`.

`.disabled(true)` turns off everything in an element and fades it. `.disabled_look(|paint| ..)` gives it another look.

## Layout

Lines (`row`, `column`), `wrap`, `stack`, `scroll`, `list` (virtual: only rows near the viewport are built, and a row's
own state goes when it does), `uneven_list` (the same with rows of any height), `tile_list` (the same with tiles that reflow),
`tiles(min)` (equal columns, as many as fit at `min` wide or more, for cards that reflow), and
`grid(rows, columns, cell)`: a region that scrolls both ways over rows and columns of cells, uniform or each its own
size (`Tracks`), built only near the viewport and kept while they stay there, with `.pin(rows, columns)` holding
the first few in place as headers. `ui.set_scrollbars` draws a thumb on every region with more than fits, which can
be dragged. `scroll().cull()` leaves children more than a view's length outside the region out of what's laid
out, drawn and navigated until they're scrolled near, for long content whose rows aren't all one height; they
stay mounted and keep their state.
Sizes per axis: `Px`, `Fit`, `Fill(weight)`, `Parent(fraction)`, `Screen`, with min/max in the same terms, `expand` and `shrink`
weights along the parent's axis (a set width is made smaller too with too little room, unless `.shrink(0)`), aspect ratios, padding, margins, gaps, `justify`, `align`, and absolute children
placed against their parent's box. Paint order is document order.

`.fill()` takes all the room there is, and `.when(so, |element| ..)` changes an element only if something's so.

`.on_layout(|rect| ..)` is told where something was laid out, whenever that changes, and `ui.rect_of("key")` and
`ui.scroll_of("key")` say when asked, `ui.scroll_of_axis("key", axis)` one way of a grid, and
`.on_scrolled(|info| ..)` each time it changes. `rect_of` is where it was laid out: a `transform` moves only what's shown. What `on_layout` tells comes
after the layout, so a page built from it is a frame late. In a test, `ui.arrivals()` gives what it has to say, and `Bench` hands that
to the application by itself. `ui.scroll_to_end("key")` and `scroll_to_start` go all the way, as for a log or a chat, and
`ui.scroll_to("key", offset)` to a place. `.sticks_to_end()` stays at the end as more comes. `ui.scroll_to_row("key", row)` brings a row of a list or grid into view, though only
those near what's showing have been built, and `ui.scroll_to_cell("key", row, column)` one cell. For a handler to know, keep a `Place` with `cx.memo` and give it to the element with `.place_in(&place)`.
Handlers can then read `place.get()`. To render by how large it is, take both from `let (place, size) = cx.measured("name")`.

## Input

One event type for every device: pointer down/move/up (mouse, touch, pen), scroll, fling, navigation, activate, back,
typed text and editing keys. A finger or pen dragged past a slop scrolls with momentum; a mouse has its wheel. Navigation is spatial, scrolls a
region before leaving it, and enters regions at their near end. `.group(Group::list(axis))` or `Group::free()` makes a
focus group: directions move within it (in order, or by position), `entry` picks which member takes focus coming in
(the last focused, the first, or the nearest), and each edge leaves, stops, wraps, or jumps to a key (`AtEdge::To`). Focus can follow the pointer. Elements claim the pointer only if they handle something or `blocks_pointer`,
and are pressed where they're drawn: a transform or motion moves the place they're hit as well as how they look.

### Floating, focus and controllers

`.float(Float::below().gap(4))` lifts an element out of the layout to float over everything against its parent: a
menu under its button, a tooltip beside what it describes, or with `Float::at(point)` a menu where the pointer was.
It's drawn last, clear of any clip or transform it's inside, and kept on the surface: with no room on its side it
goes to the other, and it slides along to stay within the edges. `.on_dismiss(action)` closes it when the pointer is
pressed anywhere outside it or `Back` arrives. `.focus_scope()` takes focus into it when it appears, keeps
navigation and Tab inside it, and puts focus back where it was when it goes; `.autofocus()` picks what gets focus. Anywhere else, what has
`.autofocus()` takes the focus when it first appears.

Everything has a controller route as well as a pointer one. `on_context(|at| ..)` hears a secondary press
(`Event::Secondary`, a right click) and equally `Event::Menu`, the menu button, which opens the focused element's
menu. `on_hover` has `on_focus` beside it. `ui.scroll_focused_by(point)` scrolls the focused region both ways from a
stick. Typing happens through whatever keyboard the host raises at `ui.text_input_area()`, with an input method's window beside `ui.caret_area()`, and `Event::Nav` always
moves focus, even out of an input. Tab moves focus in order when `Options::tab_moves_focus` is set. Scrollbars are
off in a bare `Ui` unless `ui.set_scrollbars` turns them on (both hosts turn them on), and a region can go without with
`.scrollbars(false)`. F12 in either host, in a debug build or with `Window::inspector`, toggles an inspector that outlines the node under the pointer.
The `focused` look shows on text fields, and on anything else once a key or a controller moves the focus
(`Options::always_show_focus` shows it after a press too). Pressing where nothing takes the focus gives it up.

### Finding what's slow

Shift and F12 in a window, or `ui.set_profiling(true)`, records the latest 240 frames and shows them over the
application: a bar for each frame, a flame graph of the one that's pressed, and the components that cost most. Copy as
text makes a short report of the same for a language model: work per frame, time by phase, each component's renders and
why, painted pictures and the slowest frames. `GUIPUI_PROFILE=<file>` saves one as the application closes,
`profile::start()` and `profile::report()` do it from code, and the MCP server has it as `ui_profile`. It sees what the
CPU does. The GPU's own time only shows as long gaps between frames with little work in them. The Bevy host doesn't
record.

Page Up, Page Down, Home and End scroll what the focus is in, or what there is to scroll, when nothing else takes them.
Focus scrolled out of sight keeps its place: a list or grid goes on building the focused row or cell however far it
scrolls, and the next `Event::Nav` brings the view back and moves on from there. `Options::nav_stays_in_view` has
it land on whatever showing is nearest in place of that, leaving the view alone, for long lists scrolled by hand
(`Window::options` takes an `Options` in both hosts).

`.hint("words")` gives an element a tooltip, shown in a window unless `Window::hints` is `None`, or where `ui.set_hints` turns them on, once the pointer has rested
on it or while it has focus. `ui.set_pixel_snap(Some(scale))` moves every element's edges onto whole physical
pixels, so hairlines stay crisp on displays scaled by 1.25 or 1.5.

### Text input

`input(value)` is a line of text the player can edit. The app holds the text: `on_change(|text| ..)` is told what
it would become after each edit and gives back whatever it likes as the next `value`, which is how limits and
filters are done. `on_submit` is Enter. The UI holds the caret and selection: arrows, Home and End, by word with
Control or Alt, Shift to select, select all, a press to place the caret, a drag to select, a double click for a word
and a triple for everything. Cut, copy and paste go through the `Platform` the host sets with `ui.set_platform`.
Control+Z undoes and Control+Y or Control+Shift+Z does again, a run of typing counting as one step.
`.multiline()` lets it hold several lines: the text wraps to the box, which grows with it, Enter starts a line
(and `on_submit` is Control and Enter, or with `.enter_submits()` Enter alone and Shift and Enter starts a line), Up and Down move between lines and are left for moving focus at the first
and last, and a selection runs across lines. An input method's text shows in place, underlined, while it's being
composed (`Event::Compose`).
There can be several cursors. Cmd or Ctrl and D picks the word at the caret and then adds the next match each time, with
Shift and L adds them all, Alt and a press adds a caret, and with Alt as well as Cmd or Ctrl, Up and Down add one on the
next line. Typing, deleting and pasting happen at each, as one step to undo, and Escape goes back to one. Fields given
the same `.cursor_group("name")` share them: matches go on into the next field, and each hears only its own change.
A right click opens a menu to copy, paste and so on, and `ui.set_text_menu` changes or removes it. By touch, holding
picks a word, with a magnifier and handles.

Ordinary text marked `.selectable()` can be selected by dragging, a word by a double click and all of it by a
triple, and copied with Control or Command and C. `.selection_group()` on what holds several, such as a chat, a log or a
table, has them selected as one: a drag goes from one to the next and scrolls on past the edge, Shift and a press extends
it, and Control or Command and A takes them all. They're copied in order, with a tab between what's side by side and a new
line between the rest. Text that isn't `.selectable()`, such as line numbers, is left out. Rows of a `list` or `grid` that
haven't been built are built to be copied, and dropped again.

`.placeholder(..)` shows while it's empty and `.password()` shows dots and keeps the text off the clipboard.
`.keyboard(Keyboard::Number)` has a phone open its keyboard for numbers, and there are others.
`.verbatim()` is for what's to be kept as it's typed, such as a name to sign in with: a phone's keyboard doesn't correct it. Text
longer than the box scrolls to keep the caret in view. `ui.text_input_area()` says where typing is happening, for
raising an on-screen keyboard, and `ui.cursor()` what the pointer should look like (an element's `.cursor(..)`, or a
text cursor over an input).

`.code(Code::default())` types as a code editor does: Tab moves lines in and Shift+Tab out, a new line starts where the
last did, and Cmd or Ctrl and `/` makes lines comments. Escape, then Tab, moves the focus on. `code_editor` in
`guipui-widgets` adds line numbers, colours for any `Language`, and marks for matches and brackets.

`rich(..)` shows a `RichText`, whose words can each have their own colour, weight, size, underline and so on, or be links,
which `.on_link(|to| ..)` hears pressed. `text(..)` takes elements among its words with `.child(..)`, and they wrap with
them. `rich_input(..)` edits a `RichText`, styles and all, and `rich_editor` in `guipui-widgets` adds the buttons. `markdown`
there shows [Markdown](guide.md#markdown). Text
read from the right works throughout. See [the guide](guide.md#styled-text).

Every key that edits text runs a named command, which a `Keymap` can give other keys. The arrows stay in a field of
several lines unless `Options::arrows_leave_text` is set, as a game might. See [the guide](guide.md#editing-text).

## Painting

Text takes the colour of the nearest element around it that has one, and is white if none has. So `.background(theme.background)`
and `.color(theme.text)` on the outermost element are enough for a page. Set `Window::background` to the same colour, as
it shows for a moment before the first frame and while resizing.

The display list is rects (rounded, each corner by its own amount with `.corners(Corners::top(4.0))`, per-side
borders, box shadows), gradients (`.gradient(from, to, angle)`), soft shadows (`.soft_shadow(color, offset, blur)`),
text, images (SVG, host textures, assets, tiled), clips, transforms, and layers. `.transition(seconds)` eases an
element's paint whenever it changes, between states such as hovered or when it's given new colours. Text stays on
one line with an ellipsis at its end (`.truncate()`) or in its middle (`.truncate_middle()`), or cut off (`.no_wrap()`), and
`Fonts::load_system_fonts` adds the machine's fonts for glyphs the loaded ones lack. Both backends:

- blend premultiplied in linear light into sRGB-encoded targets,
- shade shapes from the same signed distance function over the same area (the rect grown by a pixel),
- sample glyph masks, SVG rasters and pictures bilinearly as straight colour,
- clip to whole pixels tested at their centres, or to an edge that turns with what it's in.

### Layers

Some things are drawn apart, then put down as one. That happens by itself, and only where it makes a difference:

- `.opacity(0.5)` fades an element with everything in it, so what's behind doesn't show through what's in front.
- `.clip()` cuts what's in an element to its shape, with rounded corners when it has them. Images are cut to theirs.
- `.blend(Blend::Multiply)` mixes an element with what's under it. There's `Screen` and `Add` too.
- `.backdrop_blur(8)` blurs what's behind an element with a partly clear background, like frosted glass. In a faded or
  blended element, or one whose rounded corners cut something, it blurs only what's drawn in that same element.

In Bevy, things in a faded element fade one by one, clips are square, and there's no blending or blur. Hosts of your own
can do the same with `paint::layers::flattened`.

### Turning in space

A `Transform` moves, sizes and turns an element with everything in it, and what's in it is pressed where it shows. Its
`origin` is what stays put as it's sized or turned, as a part of the element's own size: the middle, 0.5 and 0.5, unless set. Its
`turn` is in space, with perspective from `distance` away: `Turn::across(0.4).then(Turn::down(0.2))` moves its front to
the right, then down. `lift` raises it off its own face first, which is how six elements make a cube, and `one_sided`
hides it from the pointer and the keyboard as well as from sight once it faces away. The kitchen sink has a cube with
controls on every side. Words and pictures are drawn again at the size they're shown. Those that are neither turned nor tilted are as sharp as any others
once they've been still for a tenth of a second, and a little softer as they move.

### Shaders

`.effect(..)` changes how an element, and all that's in it, looks with a program of your own on the GPU: foil, water, a
card burning away. `ui.set_overlay(..)` does it to everything the window shows. What's under one works as it did.
`.effect_by(..)` works one out for each frame, as `.motion(..)` does.
The guide [has an example](guide.md#shaders).

### Canvases

A `Canvas` (`guipui::paint::canvas`) is a picture the application draws itself and shows with `canvas(&it)`: a game's frame,
a drawing, a chart, a thumbnail. It's drawn on the CPU and shown as a picture, so every renderer shows it alike.

- `Canvas::new(width, height)` has pixels of its own and is stretched over whatever box it's shown in.
  `it.draw(|painter| ..)` draws into it at any time; build the interface again afterwards so the change shows. A copy of a `Canvas`
  is the same canvas, and only equal to its copies.
- `Canvas::from(pixmap)` begins with a picture in it, `it.write(x, y, &pixmap)` puts one in place of a part, and `it.pixmap()` is what it has.
- `painted(deps, paint)` is painted on demand at exactly the pixels it's shown at, in logical units, by
  `paint(painter, &deps)`. It keeps its picture across rebuilds, painting again only when its size or the screen's
  density changes or a rebuild brings different `deps`. `paint` is a plain `fn`, so it can't capture anything:
  whatever the picture shows comes through `deps`, which keeps the picture from going stale. Keep `deps` cheap to
  compare (an id or revision for anything big), and round floats that drift so tiny changes don't repaint.
- A `Painter` clears, fills and outlines rounded rects, draws circles, lines and lines through points with round ends, blits
  pictures at their own size or stretched, and draws SVGs. A `Path` is any outline of lines and curves
  (`move_to`, `line_to`, `quad_to`, `curve_to`, `close`, or `Path::polygon(&points)`), which `fill` colours in,
  `fill_with` colours by place as for a gradient, and `stroke` draws along. `painter.pixels()` is the `Pixmap` itself, for anything
  else. Shapes are antialiased and blend in linear light.
- Follow the pointer over one with `.on_pointer(..)`, whose event carries where it is within the element.

`strokes(all)` draws lines and curves on the GPU, for those that move or that there are many of. `drawn(deps, draw)` of `guipui-2d` has
sprites and shapes there as well, and `raw` and `drawn_by` in `guipui_wgpu::draws` whatever you draw with wgpu.
`native(name, given)` has a view of the phone's or the Mac's own there:
see [native.md](native.md#views-of-the-systems-own).

A canvas, a scene, a model and a `Panel` are each a `Picture`. `picture(&it)` shows one in the page, `Sheet::shown` on a sprite and `Cover::shown`
on a model: see [the guide](guide.md#pictures). `panel(&screen)` is a part of the page that shows on a `Panel`, to be pressed, typed in and
read there, as on [a computer in a 3D world](guide.md#panels).

Only the part of a canvas that was drawn on is sent to the GPU again, or all of it in Bevy and for one that's `painted`. One that doesn't change costs next to nothing after its first frame. So
many small ones that all change cost more than one large one. [What costs most](guide.md#what-costs-most) has numbers.

`guipui-bevy`'s parity tests render scenes on the GPU and the CPU and require every pixel to match within 3 levels of
light. Its `Filmstrip` test fixture (`bevy/guipui-bevy/tests/support`) goes further: it drives a `Ui` through steps
(events, frames, new trees), sends every frame to a real surface, and requires each GPU frame to match the CPU drawing
of one of the last few display lists submitted, so a frame where a batch is missing, stale, or a frame late fails the
test with its number. `GUIPUI_FILMSTRIP=<dir>` saves the frames that changed and any mismatch beside its reference. The
`faults` feature (on only for the crate's own tests) injects blank frames, late materials and late meshes to prove
the fixture catches them.

## Using it in Bevy

Add `GuipuiPlugin`, spawn a `surface_camera` for a target and layer, and a `Surface` whose `commands` you set from
`ui.display_list()` each frame (`set_if_neq` keeps unchanged surfaces from rebuilding meshes). Share `GuipuiFonts` with each
`Ui` as its text measure. `PointerInput` gives window input as guipui events. Textures the game renders (a camera's
target, generated pictures) go in `GuipuiTextures` by `ImageId` and show through `image` elements, which is also how a
Bevy scene sits inside a panel. With feature `world`, `WorldPanel` draws a surface onto a quad, `Billboard` keeps it
facing the `PanelViewer`, and `panel_point` turns a pointer ray into the panel's pixels.

## What things are and do

Elements say what they are, as distinct from how they look, with `.role(Role::Checkbox)`, `.label(..)`,
`.description(..)`, `.checked(..)`, `.selected(..)`, `.expanded(..)`, `.value(..)`, `.disabled(..)`, `.live(..)` and
`.decorative()`, which hides all that's in it too. What they don't say is worked out where it can be: an input is a text field, something pressable a
button, and a control with no label is named by the text inside it. `ui.access_tree()` gives the whole UI that way. It
costs nothing until it's called.

`ui.perform(id, &action)` does something to an element by its id, held to what a person could do, and returns the
messages it raises. Besides pressing, typing, setting and scrolling, an element can declare actions of its own with
`.action("rotate", "Turns it a quarter", Msg::Rotate)`.

Screen readers, tests (`ui.by_role(Role::Button, "Save")`) and AI clients all work through these two, so an element of
your own that says what it is and does is open to all of them. [accessibility.md](accessibility.md) has a
checklist.

A `Command` is something the application does by name with typed arguments, offered by `.command(..)` while an element is
on screen. `ui.commands()` lists them for a palette, a menu bar, a shortcut, a test or an AI. [mcp.md](mcp.md)
shows one, and [guide.md](guide.md#menus-and-shortcuts) puts them in menus with shortcuts people can change.

## Widgets

`guipui-widgets` takes its look from a `Theme` (dark and light are built in), handed down with `.provide(theme)` and
read with `theme(cx)`, which without one follows the system. Controls with nothing of their own to remember are functions that return an element the app
finishes off: `button(&theme, "Save", Tone::Primary).on_press(Msg::Save)`, `field(&theme, value).on_change(..)`,
`icon_button`, `checkbox`, `radio`, `switch`, `segmented`, `stepper`, `slider(&theme, fraction, callback)`,
`stepped_slider(&theme, value, steps, callback)`, `number_field(props)`, which is typed or dragged by its name, `progress_bar(&theme, done, label)`, `progress_ring`, `spinner`, `level_meter`, `badge`, `avatar`, `icon`, `tabs`, `caption`, `form_row`, `card`, `divider`. `menu(&theme, items)` is a
menu's box and lines, `popup(content, float, close)` floats anything with focus held inside and closing on a press
outside or `Back`, and `dialog(&theme, title, body, close)` dims and blocks everything behind it, commands
and shortcuts too, but for commands that only read. It's as wide as `Theme::dialog_width`, 420 unless set, and one too tall for the window scrolls. `close` is done by
Escape and by a press outside it, which is anywhere that isn't in it or in what floats from inside it, so notices over it count as outside. `drawer(props, panel, page)` slides a panel
in from an edge of the page, by a finger too. `select(props)`
is a component that remembers whether it's open. `combo(props)` is a line of text with ready-made values to pick: anything can be typed, and typing lists the
values holding it under the text without taking focus, where down and up light one, Enter or a press picks it,
Enter with none lit keeps the text, and `Back` puts the list away. Its button opens them all in a list that
scrolls (`tall_menu`) and takes focus, which is the controller's way in. `tree(props)` shows branches that open and close by a press or
by left and right, with long names cut in the middle and shown whole as a hint. A branch is known by its name and those it's in, or by its `.key(..)`, and in
a tree that `scrolls` only the lines in view are made. With `open` and `on_open` the application says what's open, and `props.line_of(&path)`
is the row to scroll to. One can be `selected`, each can have something of yours at
its end, and with `on_move` they're dragged about. `toasts(..)` stacks notices in a corner, each gone after a while. `color_picker(props)`
has a square, a strip of hues and a code. `table(props)` is headings pinned
over any number of rows, built only where they show. Its columns can be sorted, dragged wider and moved, and its cells, blocks
or rows selected, copied and edited, or show something of your own. `line_chart(props)` draws lines over an axis, in the colours
of `theme.series(place)`. `plane(props)` is a surface to move about and zoom, and `scrollbar(props)` a bar for scrolling of your own. `palette(props)` finds a command by typing part of its name, `menu_bar(props)` draws a
menu bar where the system has none, and `shortcuts(props)` lets people change the keys. Components take what they do as a `Callback<T, M>`, which compares, so
props still say whether to render again. `Callback::new(Msg::Picked)` is equal to another of the same, as is any closure that
captures nothing. For one that depends on something, pass it: `Callback::with(row, |row, name| Msg::Rename(*row, name))`.
A table's `Cells` work the same way, with `Cells::new` and `Cells::of`.

What they are to a test's `by_role` and to a screen reader is mostly what they're called. These may surprise:

| | `Role` |
| --- | --- |
| `segmented`, `tabs`, a panel's tab in `dock` | `Tab` |
| `radio` | `Radio` |
| `select` | `ComboBox`, and each line of it `MenuItem`, as in a `combo` and a `menu` |
| A command in the `palette` | `Choice` |
| `table` | `Grid`, with `ColumnHeader` and `Cell` |
| `drawer`, `dialog` | `Dialog` |
| `line_chart` | `Chart` |
| `plane` | `Canvas` |

Every control can be focused, shows that it is, and answers `Activate`; what opens takes focus in and gives it back;
a slider takes left and right while focused. `crates/guipui-widgets/tests/widgets.rs` drives a page of them all both
ways, and `WIDGETS_SHOT=<png> cargo test -p guipui-widgets it_draws` draws it.

### Panels

`dock` shows panels side by side and in tabs. Dragging a tab to a side of a panel makes a new one there, dragging it
among other tabs joins them, and the lines between are dragged to resize. A tab's menu does the same without dragging.
The application keeps the arrangement, a `Dock`, and can save it:

```rust
let layout = Dock::row([(1.0, Dock::tabs(["files", "search"])), (3.0, Dock::tabs(["editor"]))]);
dock(DockProps::new("dock", layout, panels, Callback::new(Msg::Arranged)))
```

A panel is made when its tab is first shown, and keeps its state, moved or hidden, until it's closed.
