//! Игра в терминале: клавиши, мышь, файлы и настоящие часы.

use std::io::{self, stdout};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind, MouseButton, MouseEventKind,
};
use ratatui::crossterm::execute;

use crate::app::{App, Wish};
use crate::game::Game;
use crate::input::{KeyCode, Mouse};
use crate::settings::Settings;
use crate::sound::Beeper;
use crate::{save, screen};

/// Кадр. Чаще незачем: спешить тут некуда.
const FRAME: Duration = Duration::from_millis(50);
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// Если компьютер уснул, мир не должен наверстать всё разом.
const LONGEST_STEP: Duration = Duration::from_millis(250);

pub fn main() -> io::Result<()> {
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
    // `run` возвращает терминал в исходное состояние и при ошибке, и при панике, но о мыши не знает.
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(stdout(), DisableMouseCapture);
        before(info);
    }));
    let result = ratatui::run(|terminal| play(terminal, &mut app, &path));
    let _ = execute!(stdout(), DisableMouseCapture);
    result
}

fn new_game() -> Game {
    let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(812, |now| now.as_nanos() as u64);
    Game::new(seed)
}

fn listen_to_mouse(on: bool) -> io::Result<()> {
    if on { execute!(stdout(), EnableMouseCapture) } else { execute!(stdout(), DisableMouseCapture) }
}

fn play(terminal: &mut DefaultTerminal, app: &mut App, path: &Path) -> io::Result<()> {
    let start = Instant::now();
    let mut last = start;
    let mut saved = start;
    let mut settings = app.settings;
    let mut beeper = Beeper::new();
    listen_to_mouse(settings.mouse)?;
    loop {
        terminal.draw(|frame| screen::draw(frame, app))?;
        let deadline = last + FRAME;
        while event::poll(deadline.saturating_duration_since(Instant::now()))? {
            match react(app, event::read()?) {
                Wish::Continue => {}
                // Погибшего сохранять незачем, его файл уже стёрт.
                Wish::Quit if app.over => return Ok(()),
                Wish::Quit => return save::store(path, &app.game),
                Wish::NewGame => app.start_again(new_game()),
            }
        }
        if app.settings != settings {
            if app.settings.mouse != settings.mouse {
                listen_to_mouse(app.settings.mouse)?;
            }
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
            beeper.play(cue, now - start);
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

fn react(app: &mut App, event: Event) -> Wish {
    match event {
        Event::Key(key) if key.kind != KeyEventKind::Release => {
            key_of(key.code).map_or(Wish::Continue, |key| app.press(key))
        }
        Event::Mouse(mouse) => {
            let (x, y) = (mouse.column, mouse.row);
            let mouse = match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => Mouse::Click(x, y),
                MouseEventKind::Down(MouseButton::Right) => Mouse::Back,
                MouseEventKind::ScrollUp => Mouse::Wheel { x, y, up: true },
                MouseEventKind::ScrollDown => Mouse::Wheel { x, y, up: false },
                MouseEventKind::Moved | MouseEventKind::Drag(_) => Mouse::Move(x, y),
                _ => return Wish::Continue,
            };
            app.point(mouse)
        }
        _ => Wish::Continue,
    }
}

fn key_of(code: event::KeyCode) -> Option<KeyCode> {
    Some(match code {
        event::KeyCode::Char(letter) => KeyCode::Char(letter),
        event::KeyCode::Enter => KeyCode::Enter,
        event::KeyCode::Esc => KeyCode::Esc,
        event::KeyCode::Tab => KeyCode::Tab,
        event::KeyCode::BackTab => KeyCode::BackTab,
        event::KeyCode::Backspace => KeyCode::Backspace,
        event::KeyCode::Up => KeyCode::Up,
        event::KeyCode::Down => KeyCode::Down,
        event::KeyCode::Left => KeyCode::Left,
        event::KeyCode::Right => KeyCode::Right,
        event::KeyCode::Home => KeyCode::Home,
        event::KeyCode::End => KeyCode::End,
        event::KeyCode::PageUp => KeyCode::PageUp,
        event::KeyCode::PageDown => KeyCode::PageDown,
        event::KeyCode::F(number) => KeyCode::F(number),
        _ => return None,
    })
}
