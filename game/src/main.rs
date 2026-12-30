//! Asteroid Harvest: игра про старателя в поясе астероидов.

mod app;
mod format;
mod game;
mod journal;
mod menu;
mod screen;

use std::io;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

use app::{App, Wish};
use game::Game;

/// Кадр. Чаще незачем: спешить тут некуда.
const FRAME: Duration = Duration::from_millis(50);
/// Если компьютер уснул, мир не должен наверстать всё разом.
const LONGEST_STEP: Duration = Duration::from_millis(250);

fn main() -> io::Result<()> {
    // `run` возвращает терминал в исходное состояние и при ошибке, и при панике.
    ratatui::run(play)
}

fn new_game() -> Game {
    let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(812, |now| now.as_nanos() as u64);
    Game::new(seed)
}

fn play(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut app = App::new(new_game());
    let mut last = Instant::now();
    loop {
        terminal.draw(|frame| screen::draw(frame, &app))?;
        let deadline = last + FRAME;
        while event::poll(deadline.saturating_duration_since(Instant::now()))? {
            if let Event::Key(key) = event::read()?
                && key.kind != KeyEventKind::Release
            {
                match app.press(key.code) {
                    Wish::Continue => {}
                    Wish::Quit => return Ok(()),
                    Wish::NewGame => app = App::new(new_game()),
                }
            }
        }
        let now = Instant::now();
        app.advance((now - last).min(LONGEST_STEP));
        last = now;
    }
}
