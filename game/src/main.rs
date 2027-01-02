//! Asteroid Harvest: игра про старателя в поясе астероидов.

mod app;
mod city;
mod format;
mod game;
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
mod terminal;
mod windows;

fn main() -> std::io::Result<()> {
    terminal::main()
}
