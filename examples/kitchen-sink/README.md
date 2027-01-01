# Kitchen sink

A gallery of things to make with guipui. Each one runs live beside its source, written once with `rsx!` and once
with plain builders. The source shown is the compiled file itself, and tests check that both lay out the same.

```
cd examples
cargo run -p kitchen-sink              # the overview
cargo run -p kitchen-sink -- tab_bar   # straight to one entry
```

![The contribution calendar](shots/contributions.png)

## Where to look

Demos are in `src/demos/<name>/rsx.rs` and `builders.rs`. Reusable components are in `src/kit/`.

| How do I... | Look at |
| --- | --- |
| keep state and change it? | `state` |
| send a message to the whole application? | `theming`, then `src/app.rs` |
| place things, and make them fit the window? | `layout`, `scrolling` |
| theme everything, live? | `theming` |
| build an element of my own? | `tab_bar`, `contributions`, `painting` |
| animate? | `animation`, `src/kit/spring.rs` |
| add buttons, ticks, switches and choices? | `buttons`, `checkboxes`, `switches`, `radios`, `sliders` |
| take text, and limit or filter it? | `text_fields`, `text_area` |
| offer a list to pick from? | `selects`, `combos` |
| pick a date or a colour? | `date_pickers`, `color_pickers` |
| split things into pages, sections or steps? | `tabs`, `accordion`, `wizards` |
| show a great many rows? | `long_list` (all one height), `conversation` (any height), `many_tiles`, `table` |
| show things inside things? | `tree` |
| zoom with two fingers? | `zooming` |
| place things on a board that's moved and zoomed? | `planes` |
| open a menu from a button? | `menu_buttons` |
| let people put things in order? | `reorder`, `boards` (between lists) |
| draw a chart? | `line_chart`, `bar_chart`, `donut` |
| show progress, a state or a person? | `progress`, `badges`, `avatars` |
| find an icon? | `icons` |
| open something on top? | `tooltips`, `popovers`, `context_menus`, `dialogs`, `toasts` |
| run something later? | `cx.effect` in `progress` and `buttons` |
| change the cursor? | `cursors` |
| add a keyboard shortcut? | `shortcuts` |
| show a picture or an SVG? | `images` |
| put controls, a painting or a scene on something in a 3D world? | `studio`, `src/kit/studio.rs` |
| put controls on something round or bent? | `arcade`, `src/kit/arcade.rs` |
| test an interface without a window? | `src/tests.rs` |

## Keys

- Cmd K (Ctrl K elsewhere) searches, and Enter opens the best match.
- Tab and Shift Tab move between controls. The arrows move within lists, charts, calendars and sliders.
- Enter presses. Alt with the arrows, Home or End moves a row to reorder.
- F12 shows how anything is laid out, in a debug build.

## Limits

- Dates are in UTC, as the standard library doesn't know the time zone.
- The contribution calendar scrolls sideways in a window narrower than about 1080, starting from its oldest week.
- Charts take labels and numbers, not times, and have one axis. Below zero counts as none.

## Pictures

`KITCHEN_SINK_SHOTS=<folder> cargo test -p kitchen-sink it_draws` saves every page in light and dark.
Add `KITCHEN_SINK_ONLY=tab_bar,donut` for just some.

## Credits

The creatures in `assets/creatures` were made for guipui, and are under its license.
