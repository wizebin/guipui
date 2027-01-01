use guipui::command::{Command, CommandInfo};
use guipui::component::{Cx, Update};
use guipui::element::Element;
use guipui::event::{Key, Shortcut};
use guipui::keymap::Keymap;
use guipui::menu::Menu;
use guipui::style::Length;
use guipui_macros::{component, rsx};
use guipui_widgets::menu_bar::{MenuBarProps, menu_bar};
use guipui_widgets::shortcuts::{ShortcutsProps, shortcuts};
use guipui_widgets::theme::theme;

use crate::app::Msg;

/// `Ui::set_keymap` does this for a whole application. A demo can only see to its own.
fn offer(keymap: &Keymap, name: &'static str, letter: char, does: Update) -> Command<Msg> {
    let command = Command::simple(name, "", does).private();
    let usual = Shortcut::main(Key::Character(letter)).shift();
    keymap.over(name, Some(usual)).into_iter().fold(command, Command::shortcut)
}

fn usual(command: &Command<Msg>, letter: char) -> CommandInfo {
    CommandInfo { usual_shortcut: Some(Shortcut::main(Key::Character(letter)).shift()), ..command.info() }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let keymap = cx.state("keymap", Keymap::default);
    let said = cx.state("said", || "Nothing chosen yet");
    let grid = cx.state("grid", || true);
    let commands = vec![
        offer(keymap.get(), "publish", 'p', said.set("Published")),
        offer(keymap.get(), "archive", 'a', said.set("Archived")).only_if(!grid.get(), "the grid is showing"),
        offer(keymap.get(), "show_grid", 'g', grid.toggle()).checked(*grid.get()),
    ];
    let infos = commands.iter().zip(['p', 'a', 'g']).map(|(command, letter)| usual(command, letter)).collect();
    let menus = vec![
        Menu::new("File").command("publish").separator().command("archive"),
        Menu::new("View").command("show_grid"),
    ];
    let bar = MenuBarProps::new(menus, commands.clone(), keymap.get().clone());
    let changing = ShortcutsProps::new(infos, keymap.get().clone(), keymap.setter().into());
    let page = rsx! {
        <column gap=16 width={Length::Fill(1.0)} max_width=420>
            {menu_bar(bar)}
            <text key="said" font_size=18 weight=600 color={theme.accent}>{*said.get()}</text>
            {shortcuts(changing)}
        </column>
    };
    commands.into_iter().fold(page, Element::command)
}
