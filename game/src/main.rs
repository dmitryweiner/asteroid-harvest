//! Asteroid Harvest: игра про старателя в поясе астероидов.

mod app;
mod format;
mod game;
mod journal;
mod menu;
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
mod windows;

use std::io;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

use app::{App, Wish};
use game::Game;
use settings::Settings;
use sound::Beeper;

/// Кадр. Чаще незачем: спешить тут некуда.
const FRAME: Duration = Duration::from_millis(50);
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// Если компьютер уснул, мир не должен наверстать всё разом.
const LONGEST_STEP: Duration = Duration::from_millis(250);

fn main() -> io::Result<()> {
    match std::env::args().nth(1).as_deref() {
        None => {}
        Some("--version") => {
            println!("asteroid-harvest {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some(other) => {
            return Err(io::Error::other(format!("не знаю ключа {other}. Есть только --version")));
        }
    }
    let path = save::default_path()?;
    let mut app = match save::load(&path)? {
        Some(game) => App::resumed(game),
        None => App::new(new_game()),
    };
    app.settings = Settings::load(&Settings::path(&path));
    // `run` возвращает терминал в исходное состояние и при ошибке, и при панике.
    ratatui::run(|terminal| play(terminal, &mut app, &path))
}

fn new_game() -> Game {
    let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(812, |now| now.as_nanos() as u64);
    Game::new(seed)
}

fn play(terminal: &mut DefaultTerminal, app: &mut App, path: &Path) -> io::Result<()> {
    let mut last = Instant::now();
    let mut saved = Instant::now();
    let mut settings = app.settings;
    let mut beeper = Beeper::new();
    loop {
        terminal.draw(|frame| screen::draw(frame, app))?;
        let deadline = last + FRAME;
        while event::poll(deadline.saturating_duration_since(Instant::now()))? {
            if let Event::Key(key) = event::read()?
                && key.kind != KeyEventKind::Release
            {
                match app.press(key.code) {
                    Wish::Continue => {}
                    // Погибшего сохранять незачем, его файл уже стёрт.
                    Wish::Quit if app.over => return Ok(()),
                    Wish::Quit => return save::store(path, &app.game),
                    Wish::NewGame => {
                        let settings = app.settings;
                        *app = App::new(new_game());
                        app.settings = settings;
                    }
                }
            }
        }
        if app.settings != settings {
            settings = app.settings;
            if let Err(error) = settings.store(&Settings::path(path)) {
                app.say(format!("Настройки не записались: {error}"));
            }
        }
        let now = Instant::now();
        let was_over = app.over;
        app.advance((now - last).min(LONGEST_STEP));
        last = now;
        if let Some(cue) = app.cue.take() {
            beeper.play(cue, now);
        }
        app.settings.mute = beeper.is_mute();
        if app.over && !was_over {
            save::erase(path)?;
        } else if !app.over && saved.elapsed() >= SAVE_EVERY {
            saved = now;
            if let Err(error) = save::store(path, &app.game) {
                app.say(format!("Сохранить не удалось: {error}"));
            }
        }
    }
}
