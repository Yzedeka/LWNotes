#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod gfx;
mod model;
mod note_window;
mod settings_window;
mod winutil;

fn main() {
    app::run();
}
