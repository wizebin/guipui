# Contributing to guipui

## Before sending a change

```sh
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace --features guipui-2d/live
cd examples
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

The tests need a GPU, as `guipui-wgpu` and `guipui-bevy` hold what it draws to what the CPU does. Without one, leave those
two out with `--exclude`. GitHub's machines have none, so its run does that too. Rust 1.92 is the oldest that builds it.

The examples are a workspace of their own. Something new to use usually belongs in the kitchen sink, written both with
`rsx!` and with builders, and in the [guide](docs/guide.md).

## Where things are

`crates/guipui/src` is the core, which knows nothing of windows, engines or GPUs:

| | |
| --- | --- |
| `element`, `component`, `style`, `group`, `tracks` | What an interface is made of |
| `event`, `keymap`, `command`, `menu`, `file` | What comes in, and what an application offers |
| `ui` | The running interface, `Ui`, with a file for each thing it does: `focus`, `pointer`, `scroll`, `edit` and so on. `ui/tree` keeps the elements between frames and lays them out |
| `paint` | Colours, pictures, shaders and the display list, and `raster`, which draws one on the CPU |
| `text` | Measuring, fonts, editing commands and plugins |
| `access`, `platform`, `profile`, `geometry`, `id` | What screen readers are told, what a host provides, and what everything shares |

A module with others in it is `name.rs` beside a folder called `name`, and never `mod.rs`, except for what tests share.

## Writing docs and comments

- Be as short as possible. Readers pay in time, and models in tokens.
- Say what it does, not what it doesn't.
- Leave out history and reasons for a change. Only the notes on breaking changes in [changes.md](docs/changes.md) have any.

## What belongs here

Options that any interface could use. What one kind of application needs is made from them, in that application.

## Keep yourself out of it

guipui and its sample apps shouldn't carry the details of whoever worked on them.

- `git config core.hooksPath .githooks` once has `scripts/check-private.sh` run before each commit and push. It looks for
  your user name, home folder, keys, and private addresses on commits. The tests on GitHub run it too.
- Put other words to look for, such as a company's name, in `.private-words`, which git ignores.
- A compiled program holds the paths of the source it came from. `scripts/build.sh`, `scripts/build-web.sh` and
  `scripts/build-linux.sh` leave those out, and fail if any are left.
