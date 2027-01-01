# Accessibility

A guipui window works with screen readers without any setup: VoiceOver on macOS and iPhones, TalkBack on Android,
Narrator and NVDA on Windows, Orca on Linux, and whatever reads a web page. The same description of the interface serves tests (`ui.by_role(..)`) and, if the application allows it, AI
clients ([mcp.md](mcp.md)). So saying what an element is and does, once, covers all of them.

It goes through [AccessKit](https://accesskit.dev). Nothing is worked out until a screen reader asks for the interface,
and after that only what changed is sent. `Window { accessible: false, .. }` turns it off, for an application that
describes itself some other way.

A browser doesn't say whether anything is reading a page, so there the interface is always kept as unseen elements over
the canvas, with the usual ARIA roles, brought up to date ten times a second at most. `Window::accessible` turns that off
too.

## What you get for free

- Text is read. Something with `on_press` is a button, named by the text in it. An `input` is a text field, read by
  character, word and line, with its caret and selection. A `.password()` is announced as one and is only ever dots.
- A `list` or `grid` says how many rows it has, though only those near the view exist, and which row each is.
- A `.hint(..)` is also the element's description.
- With a `.focus_scope()` open, what's behind it is out of reach, for a screen reader as for the keyboard.
- Every control in `guipui-widgets` says what it is, its state and its value.

## Say what can't be worked out

```rust
row()
    .on_press(Msg::Mute)
    .role(Role::Switch)
    .label("Mute")
    .description("Silences this track only")
    .checked(muted)
    .child(icon)
```

| | |
| --- | --- |
| `.role(Role::..)` | What it is. |
| `.label(..)` | Its name. Needed wherever there's no text inside, as with an icon. |
| `.description(..)` | More about it, read after the name. |
| `.checked(..)`, `.selected(..)`, `.expanded(..)` | Its state. |
| `.value(..)`, `.range(min, max, step)` | A number it holds. |
| `.value_text(..)` | That number in words, as "40 percent" or "Medium". |
| `.disabled(true)` | Nobody can focus or use it or anything in it: not a pointer, a key, a screen reader or an AI. It fades, unless `.disabled_look(..)` says otherwise. |
| `.level(..)`, `.position(which, of)` | How deep a heading or tree line is, and which of a set something is, both from 1. |
| `.live(Live::Polite)` | What's inside is read out when it changes, as for "Saved". `Role::Alert` interrupts. |
| `.decorative()` | Not there at all, for something that only repeats what's beside it. |

These also work on a component from outside, as in `select(props).label("Creature")`.

## Let it be used

A screen reader does what a person could: press, focus, scroll, type. Two things need saying.

```rust
dial
    .on_set_value(|angle| Msg::Turn(angle))
    .action("straighten", "Turns it back upright", Msg::Turn(0.0))
```

`on_set_value` hears a new `value`, already checked against `range`, and lets it be stepped up and down. `action` is
anything else the element does that a person would do with a drag, a gesture or a double click.

No screen reader is told of custom actions by AccessKit yet, so each is also given as a button beside the element (or in
it, for something that holds others), called "Straighten, " and the element's name.

## Checklist for an element of your own

1. Does it have a role? If none fits, `Role::Group` or `Role::Image` with a good label is better than a wrong one.
2. Does it have a name, and does the name say what it's for and not what it looks like?
3. Can Tab reach it (`on_press` or `.focusable(true)`), and does it look different when it has focus (`.focused(..)`)?
4. Is everything its colour, shape or place says also said by a state, a value or a description?
5. Can everything a pointer does to it be done by a press, a key, `on_set_value`, `on_context` or an `action`?
6. If it changes by itself and that matters, is it `.live(..)`?
7. Does a test find it by role and name and work it?

```rust
let dial = ui.by_role(Role::Slider, "Angle");
let response = ui.perform(dial.id, &AccessAction::SetValue(90.0));
```

`ui.perform` refuses, and says why, wherever a person couldn't do the thing: hidden, disabled, or behind something modal.

A view of the phone's own, in a `native` element, is read by what made it. VoiceOver and TalkBack go over all of those before or after the
interface, not at their place in it, so give each a `.label(..)`, which is read at its place.

What's on a [`Panel`](guide.md#panels) is read within the element it's written in, and can be used whether a scene shows it or not. A scene says nothing by
itself, so give what shows it a role and a label. Tab goes through a panel while it shows. The arrows don't go onto one or off it: give a shortcut, or a button beside the
scene, that does with `ui.focus_key(..)`.

## Try it by hand

- **macOS**: Command and F5 turns VoiceOver on. Control, Option and an arrow moves; with Space added it presses. Turn it
  off the same way. Accessibility Inspector, which comes with Xcode, shows the tree without speaking.
- **Windows**: Control, Windows and Enter starts Narrator. Caps Lock and an arrow moves. Accessibility Insights shows the
  tree.
- **Linux**: Super, Alt and S starts Orca.
- **An iPhone**: Settings, Accessibility, VoiceOver. A swipe right moves on and a double tap presses. Set the side
  button's triple click to turn it off again, under Accessibility Shortcut, before you begin.
- **Android**: Settings, Accessibility, TalkBack, with the same swipes. `adb exec-out uiautomator dump /dev/tty` shows
  the tree of what's open.
- **A web page**: any of those. The Accessibility tab of a browser's developer tools shows the tree.

Go through one whole task with the screen off or your eyes shut. Listen for something with no name, for focus vanishing
after something closes, and for a change that nothing tells you about.

## In Bevy

`guipui-bevy-window` hands the interface to the adapter Bevy already has for its window. It sends the whole interface each time
it's drawn while a screen reader is on, as Bevy doesn't say when one has started over. While it's on, `guipui-bevy-window` takes over from
Bevy's own `AccessibilityNode` updates.

Interfaces drawn with `guipui-bevy` alone, as in a game or on a panel in the world, aren't connected. A game with one
interface filling its window can do what `guipui-bevy-window` does in `answer_access` and `announce`, with
`guipui_accesskit::bevy::bridge::Bridge`.

## What isn't there yet

- `.selectable()` text is read, but its selection isn't given.
- In a browser, moving through a long list doesn't scroll it. Its rows can be focused, which does.
- On Android a heading is read as plain text, and a menu that's folded or open isn't said to be.
