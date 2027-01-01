use guipui::element::Element;

use crate::app::Msg;
use crate::demos;

pub struct Written {
    pub show: fn() -> Element<Msg>,
    pub source: &'static str,
}

pub struct Part {
    pub path: &'static str,
    pub source: &'static str,
}

pub struct Entry {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    words: &'static str,
    pub rsx: Written,
    pub builders: Written,
    pub part: Option<Part>,
}

pub struct Group {
    pub title: &'static str,
    pub entries: &'static [Entry],
}

macro_rules! written {
    ($name:ident, $style:ident) => {
        Written {
            show: || demos::$name::$style::demo(demos::$name::$style::DemoProps {}),
            source: include_str!(concat!("demos/", stringify!($name), "/", stringify!($style), ".rs")),
        }
    };
}

macro_rules! part {
    () => {
        None
    };
    (widget $part:ident) => {
        Some(Part {
            path: concat!("crates/guipui-widgets/src/", stringify!($part), ".rs"),
            source: include_str!(concat!("../../../crates/guipui-widgets/src/", stringify!($part), ".rs")),
        })
    };
    ($part:ident) => {
        Some(Part {
            path: concat!("src/kit/", stringify!($part), ".rs"),
            source: include_str!(concat!("kit/", stringify!($part), ".rs")),
        })
    };
}

macro_rules! entry {
    ($name:ident $(from $($part:ident)+)?, $title:literal, $about:literal, $words:literal) => {
        Entry {
            id: stringify!($name),
            title: $title,
            about: $about,
            words: $words,
            rsx: written!($name, rsx),
            builders: written!($name, builders),
            part: part!($($($part)+)?),
        }
    };
}

pub const GROUPS: &[Group] = &[
    Group {
        title: "Start here",
        entries: &[
            entry!(
                state,
                "State and messages",
                "Local state lives in a component and changes through updates. Anything the whole app cares about is a message instead.",
                "counter hello click update setter begin"
            ),
            entry!(
                theming,
                "Themes",
                "Dark, light, and one of your own. Change a colour and the whole window follows.",
                "colors colours dark light custom style provide context palette"
            ),
            entry!(
                preferences,
                "System settings",
                "What the system is set to. This card follows it as it changes, whatever theme the rest of the window has.",
                "dark light reduced motion contrast accessibility prefers os"
            ),
            entry!(
                layout,
                "Layout",
                "Rows, columns, wrapping, tiles that reflow and stacks: sizes that fit, fill or are fixed.",
                "row column wrap tiles stack flex grid gap align justify responsive"
            ),
            entry!(
                profiler,
                "Profiler",
                "See what each frame was spent on, and which components cost the most.",
                "performance slow fps flame graph frame time debug measure"
            ),
        ],
    },
    Group {
        title: "Custom elements",
        entries: &[
            entry!(
                tab_bar from tab_bar,
                "Animated tab bar",
                "A bottom bar with a curved notch. The chosen icon rises into a circle, and both spring across to the next.",
                "custom notch navigation bottom mobile spring phone"
            ),
            entry!(
                contributions from contributions,
                "Contribution calendar",
                "A year of days as squares, with five levels, a legend and a tooltip for each day.",
                "custom github heatmap activity year"
            ),
            entry!(
                painting,
                "Paint your own",
                "A dial drawn with a painter, that turns by dragging and by the arrow keys.",
                "custom canvas draw painter gauge dial knob path"
            ),
            entry!(
                sprites from pond,
                "Sprites and shapes",
                "A pond drawn on the GPU by guipui-2d: fish from a sheet of pixel art, and weeds and bubbles as lines and circles.",
                "custom 2d gpu game sprite sheet pixel art shapes circle line drawn scene"
            ),
            entry!(
                scenes from room,
                "Scenes and elements",
                "A dark room with a TV that shows another scene, something in 3D, or buttons to press. One camera sees it all, and light is a scene over the rest.",
                "2d 3d game light lamp night multiply nested layers camera tv label"
            ),
            entry!(
                screens from wall,
                "Pictures within a scene",
                "A scene, something in 3D and paper that keeps what's drawn in it, each a sprite in one scene. They swing, and could be tinted, sorted or lit.",
                "2d 3d game sheet shown nested tv screen portal paper paint trail texture icon"
            ),
            entry!(
                materials from lake,
                "Materials",
                "Programs of your own on the GPU for a part of a scene: water that shows the shore above it, and reeds that lean in the wind.",
                "2d wgsl shader material water reflection ripple wind sway custom gpu"
            ),
            entry!(
                pens from sketch,
                "Pens, buttons and keys",
                "A pen draws thicker as it presses harder. The middle button moves the drawing, a double click clears it, and the keys show while they're held.",
                "sketch draw pressure stylus tablet middle mouse double click hold release wasd game"
            ),
            entry!(
                animation,
                "Animation",
                "Motion from the clock, paint that eases by itself, a spring that chases its target, and steps that follow one another.",
                "motion transition spring move easing bounce sequence steps tween finished callback"
            ),
            entry!(
                planes from widget plane,
                "Boards and maps",
                "Two thousand things and the lines between them. Drag it, scroll it, pinch it, or use the map in the corner.",
                "canvas pan zoom graph nodes map infinite board minimap"
            ),
            entry!(
                zooming,
                "Zooming",
                "Two fingers on a screen or a trackpad, or the wheel with Control held.",
                "pinch gesture zoom map scale touch"
            ),
            entry!(
                swipes,
                "Swipes",
                "Drag one of these away with a finger or the mouse. How fast it's let go counts as well as how far.",
                "gesture swipe flick dismiss drag touch finger throw delete list"
            ),
        ],
    },
    Group {
        title: "Controls",
        entries: &[
            entry!(
                buttons,
                "Buttons",
                "Four tones, icons, any shape you like, and one that's busy.",
                "press click icon loading tone"
            ),
            entry!(checkboxes, "Checkboxes", "One for each thing, and one for them all.", "tick check select all"),
            entry!(switches, "Switches", "On or off, at once.", "toggle on off"),
            entry!(
                radios from widget choice,
                "Radio buttons and segments",
                "One of a few.",
                "option choice segmented group"
            ),
            entry!(
                sliders from widget choice,
                "Sliders, steppers and numbers",
                "A value along a line, snapped if you like, counted up and down, or a number dragged by its name.",
                "range number volume spin increment scrub field undo history"
            ),
            entry!(
                rich_text,
                "Rich text",
                "Styles, links and elements in one run of words, an editor for them, and text read from the right.",
                "bold italic underline strike highlight link inline styles editor hebrew arabic rtl bidi"
            ),
            entry!(
                markdown,
                "Markdown",
                "Headings, lists, tasks, tables, code and links, from Markdown as it's written.",
                "md text document chat readme heading list table code link"
            ),
            entry!(
                text_fields,
                "Text fields",
                "A line of text, with limits, filters and passwords.",
                "input textbox password entry form type"
            ),
            entry!(
                text_area,
                "Text area",
                "Several lines, growing as they're typed.",
                "multiline input notes paragraph editor"
            ),
            entry!(
                code_editing,
                "Code editor",
                "Code in the colours the gallery shows it in, with line numbers, indenting, comments and many cursors.",
                "source syntax highlight program ide text rust tab indent"
            ),
            entry!(
                languages,
                "Languages",
                "What the editor tells apart, from a list of keywords or a parser of your own.",
                "syntax highlight keywords grammar ast javascript python sql token"
            ),
            entry!(
                plugins,
                "Editor plugins",
                "Marks behind the text, commands with keys, and what typing does, each added or turned off.",
                "extension matches selection brackets todo decoration sort code editor"
            ),
            entry!(
                hotkeys from key_log,
                "Text keys",
                "A log of each key and what it did, and every text command's key to change.",
                "keyboard shortcuts keybindings keymap hotkey rebind press log command"
            ),
            entry!(
                many_cursors,
                "Many cursors",
                "Type in several places at once, in one field or across a few.",
                "multicursor multiple selection linked edit rename match"
            ),
            entry!(selects, "Dropdowns", "Pick one from a list that opens.", "select menu option choose"),
            entry!(
                combos,
                "Comboboxes",
                "Type anything, or pick from what matches.",
                "autocomplete suggest search filter"
            ),
            entry!(
                date_pickers from widget date_picker,
                "Date pickers",
                "A month to pick from, with limits. The arrows and Page Up and Down work too.",
                "calendar day month time range"
            ),
            entry!(
                color_pickers from widget color_picker,
                "Colour picker",
                "A square, a strip of hues and a hex code.",
                "color hue hex rgb swatch"
            ),
        ],
    },
    Group {
        title: "Arranging",
        entries: &[
            entry!(
                files,
                "Files",
                "A place to drop files, and the system's own windows for opening and saving them.",
                "drop drag open save dialog picker upload download"
            ),
            entry!(
                docks,
                "Panels",
                "Panels to resize, and tabs to drag to any side of them or back together, as in a code editor.",
                "dock split pane tab drag resize layout ide vscode window"
            ),
            entry!(
                scrolling,
                "Scroll areas",
                "Down, across, by wheel, drag or keyboard.",
                "scrollbar overflow horizontal vertical"
            ),
            entry!(
                swiped_pages from widget pages,
                "Swiped pages",
                "Pages that follow a finger, with tabs of your own and a mark that goes along.",
                "tabs carousel onboarding slide gesture phone mobile pager"
            ),
            entry!(
                tabs from widget changing,
                "Tabs",
                "One page at a time. What's leaving stays until the next has settled.",
                "pages sections navigation transition"
            ),
            entry!(
                decks from deck,
                "Deck",
                "Pages that each arrive another way: a fade, a push, a wipe and a crumble. Go back half way and it turns round.",
                "slides slideshow presentation transition changing wipe dissolve"
            ),
            entry!(
                accordion from accordion,
                "Accordion",
                "Headings that open to show what's under them.",
                "collapse expand disclosure faq"
            ),
            entry!(
                wizards from wizard,
                "Wizard",
                "A task in steps, each of which says when it's ready.",
                "steps stepper onboarding setup form"
            ),
            entry!(
                cull,
                "Long pages",
                "Hundreds of rows of any height, with only those near the view laid out.",
                "cull performance scroll many"
            ),
        ],
    },
    Group {
        title: "Data",
        entries: &[
            entry!(
                table,
                "Table",
                "A hundred thousand rows. Drag over cells to select them, press a heading to sort, drag one to move it, and press a plant's name twice to change it.",
                "grid spreadsheet columns rows cells resize sort select edit"
            ),
            entry!(
                tree,
                "Tree",
                "Branches that open and close, with one selected, a count beside each, and dragging to move them.",
                "files folders outline nested hierarchy"
            ),
            entry!(
                long_list,
                "Virtual list",
                "A million rows, built only where they show.",
                "list performance many rows"
            ),
            entry!(
                selecting,
                "Selecting a log",
                "Text selected and copied across rows, whether or not they've been built.",
                "select copy text chat console group rows"
            ),
            entry!(
                many_tiles,
                "Virtual tiles",
                "A hundred thousand tiles, as many across as fit.",
                "grid gallery pictures photos performance reflow"
            ),
            entry!(
                conversation,
                "Conversation",
                "Rows of any height that stay at the newest, and hold still while older ones are read.",
                "chat messages log list bottom stick virtual"
            ),
            entry!(
                boards,
                "Drag between lists",
                "Cards that go from one column to another, with a line where they'd land.",
                "kanban board drag drop move columns cards"
            ),
            entry!(
                reorder from widget reorder,
                "Drag to reorder",
                "Drag a row, to the other list too, or move it with Alt and the arrows.",
                "sort drag drop move list"
            ),
            entry!(
                line_chart from widget line_chart,
                "Line chart",
                "Point at it, or use left and right, to read every line. Gaps stay gaps, and the same numbers are a table.",
                "graph plot area series data trend"
            ),
            entry!(
                bar_chart from chart,
                "Bar chart",
                "Side by side or stacked.",
                "graph plot column stacked data"
            ),
            entry!(
                donut from donut,
                "Donut chart",
                "Parts of a whole. Point at a slice to read it.",
                "pie graph share percent data"
            ),
            entry!(
                badges from widget badge,
                "Badges and banners",
                "A state in a word, and a count of what's waiting.",
                "tag chip label status pill count"
            ),
            entry!(
                icons from widget icons,
                "Icons",
                "The ones the widgets draw, for buttons and toolbars.",
                "symbols pictures toolbar glyph play pause bin search"
            ),
            entry!(
                avatars from widget badge,
                "Avatars",
                "Initials, status and overlapping groups.",
                "person user profile picture initials"
            ),
            entry!(
                progress from widget progress,
                "Progress",
                "How far along, or just that it's busy.",
                "loading spinner bar ring busy"
            ),
        ],
    },
    Group {
        title: "On top",
        entries: &[
            entry!(tooltips, "Tooltips", "A hint in one call, or a whole card.", "hint hover help"),
            entry!(
                popovers from popover,
                "Popovers",
                "A button with a little panel of its own.",
                "popup float panel dropdown"
            ),
            entry!(
                menu_buttons from widget menu_button,
                "Menu buttons",
                "A button with words or a picture that opens a menu.",
                "dropdown popup actions more"
            ),
            entry!(
                context_menus,
                "Context menus",
                "Right click, or the menu button of a controller.",
                "right click popup menu secondary"
            ),
            entry!(dialogs, "Dialogs", "Asks for something before anything else.", "modal popup confirm alert window"),
            entry!(
                drawers,
                "Drawers",
                "A panel that slides in over the page. Pull it out from the edge, or push it back.",
                "side panel sheet menu slide swipe navigation hamburger bottom"
            ),
            entry!(
                bars from widget bars,
                "Bars",
                "A title, the way back and tabs around a page. A folding phone has them beside it, under the clock.",
                "phone mobile tab bar rail navigation safe area iphone duo fold header"
            ),
            entry!(
                toasts from widget toast,
                "Toasts",
                "A note in the corner that leaves by itself.",
                "notification snackbar message alert"
            ),
        ],
    },
    Group {
        title: "Beyond",
        entries: &[
            entry!(
                models from creature,
                "3D models",
                "Animated creatures in a view of their own, with controls beside it and words over it.",
                "3d three dimensions model rigged skeleton bones animation glb gltf mesh creature scene wgpu"
            ),
            entry!(
                worlds from world,
                "3D worlds",
                "Blocks, lamps, fog, shadows and a day going by, and pictures of models among the words.",
                "3d three dimensions scene many models voxel terrain texture normal map lighting sun night shadow fog game camera"
            ),
            entry!(
                studio from studio,
                "A painter's room",
                "A clumsy arm paints on an easel in 3D, and a computer in there with a real list, slider and button chooses the brush.",
                "3d game panel screen computer terminal monitor interface in world texture render to paint canvas easel television diegetic"
            ),
            entry!(
                arcade from arcade,
                "An arcade",
                "A cabinet with a bulging screen and a ball that turns, each with real controls on it.",
                "3d game panel screen crt curved round bent sphere globe monitor interface in world buttons slider diegetic"
            ),
            entry!(
                backdrops from backdrop,
                "Living backdrop",
                "A gradient that flows, leans to the pointer and ripples as you press and type.",
                "animated gradient background shader colors colours ripple mesh interactive"
            ),
            entry!(
                cards from cards,
                "Cards",
                "A fanned hand to pick from, drag into order, play and burn. The court cards may be foil.",
                "game poker balatro deck fan hand drag tilt flip foil dissolve spring animation"
            ),
            entry!(
                controller from pad,
                "Controllers",
                "What each connected controller is doing. Moving the focus with one needs none of this.",
                "gamepad joystick stick trigger button xbox playstation raw input"
            ),
            entry!(
                sounds from notes,
                "Sounds and buzzes",
                "Short sounds, made up rather than read from a file, and what a phone lets a finger feel.",
                "audio music play note volume haptic vibrate vibration feedback phone"
            ),
            entry!(
                cube from cube,
                "Cube",
                "Controls on every side of a cube. Drag it to turn it, or throw it.",
                "3d three dimensions perspective rotate turn spin transform depth faces"
            ),
            entry!(cursors, "Cursors", "Every pointer there is. Move over each one.", "mouse pointer hover cursor"),
            entry!(
                shaders from shaders,
                "Shaders",
                "Your own programs on the GPU, over one element or the whole window. What's under them still works.",
                "wgsl effect gpu crt television foil holographic dissolve burn wave overlay post processing"
            ),
            entry!(
                shortcuts,
                "Keyboard shortcuts",
                "Keys that work wherever the focus is.",
                "hotkey keys accelerator command"
            ),
            entry!(
                menu_bars,
                "Menu bar",
                "With shortcuts people can change. macOS and Windows draw their own bar, and this one is for everywhere else.",
                "menus file edit native keymap rebind hotkey settings"
            ),
            entry!(
                layers,
                "Layers",
                "Frosted glass, colours that mix with what's under them, groups that fade as one, and rounded clips.",
                "blur backdrop glass opacity blend multiply screen rounded clip mask group"
            ),
            entry!(images, "Images", "Pictures and SVG.", "picture photo svg png icon canvas"),
        ],
    },
];

pub fn entries() -> impl Iterator<Item = &'static Entry> {
    GROUPS.iter().flat_map(|group| group.entries)
}

pub fn find(id: &str) -> Option<&'static Entry> {
    entries().find(|entry| entry.id == id)
}

impl Entry {
    fn score(&self, search: &str) -> Option<usize> {
        let (title, about) = (self.title.to_lowercase(), self.about.to_lowercase());
        let score_of = |word: &str| {
            if title.starts_with(word) {
                Some(4)
            } else if title.contains(word) {
                Some(3)
            } else if self.words.contains(word) || self.id.contains(word) {
                Some(2)
            } else {
                about.contains(word).then_some(1)
            }
        };
        search.to_lowercase().split_whitespace().map(score_of).sum()
    }
}

pub fn matching(search: &str) -> Vec<&'static Entry> {
    let mut found: Vec<(usize, &Entry)> =
        entries().filter_map(|entry| entry.score(search).map(|score| (score, entry))).collect();
    found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    found.into_iter().map(|(_, entry)| entry).collect()
}
