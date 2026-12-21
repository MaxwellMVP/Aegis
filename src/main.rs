#![cfg_attr(not(test), windows_subsystem = "windows")]

mod browser;
mod generator;
mod import;
mod settings;
mod ui;
mod updater;
mod vault;

fn main() -> ui::WindowResult {
    let mut arguments = std::env::args_os().skip(1);
    match arguments.next() {
        None => ui::desktop(vault::Store::windows()),
        Some(origin) if origin == browser::EXTENSION_ORIGIN => browser::run(),
        Some(_) => Ok(()),
    }
}
