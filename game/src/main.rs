//! Asteroid Harvest: игра про старателя в поясе астероидов.

mod screen;

use std::io;

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};

fn main() -> io::Result<()> {
    // `run` возвращает терминал в исходное состояние и при ошибке, и при панике.
    ratatui::run(|terminal| {
        loop {
            terminal.draw(screen::draw)?;
            if let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
                && matches!(key.code, KeyCode::Char('q' | 'й') | KeyCode::Esc)
            {
                return Ok(());
            }
        }
    })
}
