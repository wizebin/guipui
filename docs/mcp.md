# Letting an AI use your application

`guipui-mcp` lets an AI client, such as Claude, read and use a guipui application over the
[Model Context Protocol](https://modelcontextprotocol.io). The client sees elements by role and name, as a screen reader
does, and not by looking at the screen. It's off unless you add it.

## Add it

```rust
struct Drawing {
    mcp: Incoming<Msg>,
    // ..
}

impl App for Drawing {
    // .. view and update, and:
    fn incoming(&mut self, ui: &mut Ui<Msg>) -> Vec<Msg> {
        (self.mcp)(ui)
    }
}

run_app(window, |handle, _| Drawing { mcp: Mcp::new("drawing").start(move || handle.wake()), .. })
```

With `run_hooked`, and in `guipui-bevy-window`, it goes in `Hooks::incoming`. There are two ways in:

- **The client starts the application.** Give the client the command `drawing --mcp`. It talks over stdin and stdout, so
  don't `println!` in an application that does this; `eprintln!` is fine.
- **The client attaches to one that's running.** Add `.attachable(true)`, and give the client `guipui-mcp attach drawing`.
  `guipui-mcp list` says what's running.

The client then has `ui_read` (the interface as an outline), `ui_find`, `ui_act`, `ui_set_text`, `ui_press_keys`,
`ui_wait`, `ui_profile` (where the time goes, frame by frame) and `ui_picture` (which the application draws itself, so it needs no permission to capture the screen; pictures
loaded by the window from its assets folder are left out). An element's own `.action(..)`s are among what `ui_act` can do,
with nothing more to add. It can `click` and `double_click` a place in an element too, for a canvas that has nothing inside
it to name, and is refused if that would land on something else. See
[accessibility.md](accessibility.md) for how to describe one.

## Commands

A command is something the application can do in one step that a person might take many to do. Describe what it takes as
a struct, and have your usual message carry it:

```rust
#[derive(Clone, Debug, PartialEq, Typed)]
pub struct AddTriangle {
    /// The middle of it, from the top left of the drawing.
    pub position: Point,
    #[typed(default = Layer::Main)]
    pub layer: Layer,
    /// What it's a picture of, for people who can't see it.
    pub description: Option<String>,
    /// The id of the group to put it in, as list_shapes gives it.
    pub parent_group: Option<u32>,
}

enum Msg {
    Add(AddTriangle, Reply<u32>),
    List(Reply<Vec<Shape>>),
    Undo,
}

column()
    .command(Command::new("add_triangle", "Adds a triangle and gives back its id.", Msg::Add))
    .command(Command::new("list_shapes", "Every shape and group.", |(): (), reply| Msg::List(reply)).reads())
    .command(Command::simple("undo", "Takes back the last change.", Msg::Undo).only_if(can_undo, "nothing to take back"))
```

`update` answers it like any other message, so undo, checks and redrawing are the same as for a person:

```rust
Msg::Add(wanted, reply) => reply.send(self.add(wanted)), // Result<u32, String>
Msg::List(reply) => reply.done(self.shapes.clone()),
```

- **Arguments**: `Typed` (from `guipui-macros`) is for structs with named fields and for enums whose variants hold nothing. Fields can be
  numbers, text, `bool`, `Option`, `Vec`, `Point`, `Size`, or other `Typed` types. Doc comments describe them to the
  client. `#[typed(min = 0, max = 10, default = 5)]` limits one or lets it be left out, and
  `#[typed(flatten)]` puts a struct's own fields among the rest, for what several commands share. A wrong argument never reaches
  you; the client hears `position.y: expected a number, got text`.
- **Known only as it runs**: for a command read from a file, take a `Value` and say what should be in it with `.takes(Shape::Record(fields))`. It's
  checked, and its defaults filled in, before you have it.
- **Answers**: a `Reply` can be kept or sent to another thread. For slow work, call `reply.progress(0.5, "words")` and stop
  if `reply.cancelled()`. Dropping it unanswered tells the client that it got none. `Reply::unheard()` is for raising the
  same message from the interface.
- **When**: a command is on offer while its element is on screen, so a component can offer its own. Clients are told when
  the list changes. `only_if` keeps one listed but refuses it with a reason.
- **Who it's for**: `.private()` keeps one from AI clients, which can't press its shortcut either. Menu commands that open
  a dialog are usually private, as nobody but the person can answer it.
- **What it does**: `.reads()` for one that changes nothing, `.destroys()` for one that loses something for good, and
  neither for the rest. One that reads and needs no arguments is an MCP resource too, which is how to share state such as
  the document or the selection.

The registry is in `guipui` and has nothing to do with MCP: `ui.commands()` lists what's on offer and
`ui.run_command(name, &value)` runs one, as from a test. `.shortcut(..)` gives one a key, and `guipui_widgets::palette`
is a command palette over them.

## Saying no

```rust
Mcp::new("drawing")
    .approve(|proposal| match proposal.risky {
        true => Verdict::Ask(Msg::Asked(proposal.clone())),
        false => Verdict::Allow,
    })
    .on_change(Msg::Clients)
```

- **`.approve(..)`** hears of everything that would change something before it's done, with `proposal.what` in words and, for a
  command, its name and arguments in `proposal.command`, so a dialog can say it in words of its own. It isn't asked about reading, pictures, scrolling and commands that say they read. `Verdict::Ask` raises a message: show a
  dialog, then call `allow()` or `refuse()` and close the dialog in the same update. No answer in two minutes is a no, or in as long as `answer_within(..)` says.
  While it's open no client can press anything, so none can answer for the person.
- **A yes** is to one thing. When several keys are asked for at once it covers the first, and the rest are refused if what
  they'd do needs asking about too: the client is told, and can ask for them one at a time. After each answer there's most of a
  second before the next question, so a press meant for one can't answer another. A command is checked again by its title and arguments before it runs, so if what would be lost can change
  meanwhile, say in the title what that is: `Delete 3 drawings`.
- **`.needs_confirmation()`** on an element, and `.destroys()` on a command, make a proposal `risky`. With no `approve`, risky
  ones are refused and the rest are allowed.
- **`.private()`** keeps what's in an element from clients: they can't read, find, use or see it in a picture. Only a
  `.label(..)` you give it shows. The commands and shortcuts of what's inside are kept from them too. Screen readers still
  read it.
- **`.read_only(true)`** allows looking, scrolling and commands that read, and nothing else.
- **`.on_change(..)`** says who is connected. Show it. `status.finished` means the client that started the application has
  gone. That's a good time for an application that opened without a window, only for the client, to close. One with a window may be
  in use by a person, so ask first.
- **`mcp.control()`** opens and closes attaching while running, as for a setting. Closing it disconnects those attached. On
  Windows their connections stay open until they next say something, but nothing they say is heard.

## Threat model

**What's protected**: what the application holds, and what it can do.

| Who | What stops them |
| --- | --- |
| A web page, or another machine | There's no network port. It's stdin and stdout, or a Unix socket or named pipe. |
| Another user of the computer | The socket is readable by its owner only, in a folder that's checked to be the user's own and closed to others. On Windows the pipe admits only its owner and has a name that can't be guessed. |
| Someone who can set your environment | No environment variable turns it on. The application's code must ask for it, and then either `--mcp` or `.attachable(true)`. |
| An AI that's mistaken, or misled | It can do only what a person could: nothing hidden, disabled or behind a dialog. Risky things need a person's yes, and what was agreed to is checked again before it's done. |
| Words in the interface that give an AI orders | What tools give back from the interface is labelled as data and set between marks it can't forge, and letters that hide or reorder words are shown as codes. Resources are plain JSON, as the protocol has them, with no such marks. That helps the AI; it doesn't make it safe. |
| A client after secrets | Passwords are never given, nor how long they are. Private parts are left out of outlines, searches, waits and pictures. Keys that copy and paste are refused, as the clipboard isn't the application's to give. |

**What isn't**:

- A program running as the same user can attach to an application that allows it, and could do as much by other means. If
  that matters, leave `attachable` off, or put it behind a setting with `control()`.
- A client's name is what it calls itself.
- A command's answer goes to the client as it is, whatever is marked private. Leave secrets out of it.
- An AI that has read something untrusted can still be talked into something that isn't risky. Mark generously, and mark
  the settings that govern this as `.private()`.
- The client may send what it reads to a company's servers.

## Check it by hand

This opens the example, lists its tools and closes it again:

```sh
echo '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}' | cargo run -p guipui-mcp --example drawing -- --mcp
```

It speaks the 2026-07-28 version of the protocol, and the older ones that begin with `initialize`.
