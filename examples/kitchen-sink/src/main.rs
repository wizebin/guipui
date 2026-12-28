#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use guipui_window::RunError;

fn main() -> Result<(), RunError> {
    kitchen_sink::run()
}
