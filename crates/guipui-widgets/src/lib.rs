//! Themed controls for pointer, keyboard and controller.
//!
//! | Look in | For |
//! | --- | --- |
//! | [`controls`] | `button`, `icon_button`, `field`, `form_row`, `checkbox`, `switch`, `slider`, `tabs`, `panel`, `divider`, `caption` |
//! | [`dialog`], [`drawer`], [`menu`], [`menu_button`], [`menu_bar`] | What opens over the rest |
//! | [`select`], [`combo`], [`palette`], [`date_picker`] | Picking one of many |
//! | [`tree`], [`table`], [`reorder`], [`dock`] | Branches, columns, and rows and panels that can be rearranged |
//! | [`choice`], [`number_field`], [`color_picker`] | `radio`, `segmented`, `stepper`, a number to type or drag, and a colour |
//! | [`line_chart`] | Lines over an axis, with the values under the pointer |
//! | [`bars`], [`safe_area`] | A page on a phone: its title, the way back, tabs, and staying clear of the clock |
//! | [`changing`] | What's leaving, kept until what replaces it has settled |
//! | [`pages`], [`fade`] | Pages a finger swipes between, and fading out at the edges |
//! | [`plane`] | Things on a surface that moves and zooms, such as a map or a board |
//! | [`scrollbar`] | For what an application scrolls itself |
//! | [`badge`], [`progress`], [`toast`] | Counts, faces, how far along things are, and notices |
//! | [`code`], [`rich`] | Editors for code and styled text |
//! | `markdown` | Markdown, with the feature of that name |
//! | [`theme`], [`words`], [`icons`] | How they look and what they say |

pub mod badge;
pub mod bars;
pub mod changing;
pub mod choice;
pub mod code;
pub mod color_picker;
pub mod combo;
pub mod controls;
pub mod date_picker;
pub mod dates;
pub mod dialog;
pub mod dock;
pub mod drawer;
pub mod fade;
pub mod hsv;
pub mod icons;
pub mod language;
pub mod line_chart;
#[cfg(feature = "markdown")]
pub mod markdown;
pub mod menu;
pub mod menu_bar;
pub mod menu_button;
pub mod number_field;
pub mod pages;
pub mod palette;
pub mod plane;
pub mod progress;
pub mod reorder;
pub mod rich;
pub mod safe_area;
pub mod scrollbar;
pub mod select;
pub mod shortcuts;
pub mod table;
pub mod theme;
pub mod toast;
pub mod tree;
pub mod words;
