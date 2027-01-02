//! Asteroid Harvest: игра про старателя в поясе астероидов.

mod app;
#[cfg(target_arch = "wasm32")]
mod canvas;
mod city;
mod format;
mod game;
#[cfg(any(test, target_arch = "wasm32"))]
mod grid;
mod input;
mod journal;
mod menu;
mod neighbours;
mod notice;
mod palette;
mod planet_picture;
mod planets;
mod portrait;
mod radar;
mod rock_picture;
mod save;
mod screen;
mod settings;
mod sky;
mod sound;
#[cfg(not(target_arch = "wasm32"))]
mod terminal;
#[cfg(target_arch = "wasm32")]
mod web;
mod windows;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::io::Result<()> {
    terminal::main()
}

#[cfg(target_arch = "wasm32")]
fn main() {
    web::main();
}
