use guipui::component::Callback;
use guipui::element::{Element, row, scroll, spacer, text};
use guipui::style::Length;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::dialog::dialog;
use guipui_widgets::shortcuts::{ShortcutsProps, shortcuts};
use guipui_widgets::theme::Theme;

use super::menus::changeable;
use super::parts::{number_field, pair};
use crate::app::documents::Then;
use crate::app::fields::Field;
use crate::app::{App, Dialog, Msg};

fn words(theme: &Theme, words: &str) -> Element<Msg> {
    text(words).font_size(theme.text_size).color(theme.muted).width(Length::Fill(1.0))
}

pub fn dialogs(theme: &Theme, app: &App) -> Option<Element<Msg>> {
    Some(match app.dialog? {
        Dialog::Unsaved(then) => {
            let why = match then {
                Then::New => "Starting a new drawing will lose the changes since you last saved.",
                Then::Open => "Opening another drawing will lose the changes since you last saved.",
                Then::Close => "Closing will lose the changes since you last saved.",
            };
            let buttons = row()
                .width(Length::Fill(1.0))
                .gap(8)
                .child(
                    button(theme, "Don't save", Tone::Danger)
                        .key("discard")
                        .needs_confirmation()
                        .on_press(Msg::DialogDiscard),
                )
                .child(spacer())
                .child(button(theme, "Cancel", Tone::Plain).key("cancel").on_press(Msg::CloseDialog))
                .child(button(theme, "Save", Tone::Primary).key("save").autofocus().on_press(Msg::DialogSave));
            dialog(theme, "Save your changes?", vec![words(theme, why), buttons], Msg::CloseDialog)
        }
        Dialog::ChangedElsewhere => {
            let why = "Something else has changed this file since you opened it. Saving now would replace that.";
            let buttons = row()
                .width(Length::Fill(1.0))
                .gap(8)
                .child(
                    button(theme, "Replace it", Tone::Danger)
                        .key("replace")
                        .needs_confirmation()
                        .on_press(Msg::DialogSave),
                )
                .child(spacer())
                .child(button(theme, "Cancel", Tone::Plain).key("cancel").on_press(Msg::CloseDialog))
                .child(
                    button(theme, "Save as…", Tone::Primary).key("save-as").autofocus().on_press(Msg::DialogDiscard),
                );
            dialog(theme, "The file has changed", vec![words(theme, why), buttons], Msg::CloseDialog)
        }
        Dialog::Shortcuts => {
            let commands = changeable(app);
            let on_change = Callback::new(Msg::Remap);
            let list = shortcuts(ShortcutsProps { commands, keymap: app.keymap.clone(), on_change });
            let list =
                scroll().key("shortcuts").width(Length::Fill(1.0)).height(420).child(list.width(Length::Fill(1.0)));
            let buttons = row()
                .width(Length::Fill(1.0))
                .child(spacer())
                .child(button(theme, "Done", Tone::Primary).key("done").autofocus().on_press(Msg::CloseDialog));
            dialog(theme, "Keyboard shortcuts", vec![list, buttons], Msg::CloseDialog)
        }
        Dialog::PageSize => {
            let sizes = pair(
                number_field(Field::PageWidth, "W", "Page width", app.field(Field::PageWidth)),
                Some(number_field(Field::PageHeight, "H", "Page height", app.field(Field::PageHeight))),
            );
            let buttons = row()
                .width(Length::Fill(1.0))
                .child(spacer())
                .child(button(theme, "Done", Tone::Primary).key("done").on_press(Msg::CloseDialog));
            dialog(theme, "Page size", vec![sizes, buttons], Msg::CloseDialog)
        }
    })
}
