//! Клавиши: что происходит, когда игрок их нажимает.

use std::time::Duration;

use ratatui::crossterm::event::KeyCode;
use world::Command;

use crate::game::{Game, SPEEDS};
use crate::journal::refusal;
use crate::menu::{self, Choice, Page};

/// Столько держится подсказка внизу экрана.
const TOAST: Duration = Duration::from_secs(4);

pub struct App {
    pub game: Game,
    /// Открытые меню: страница и выбранная строка. Видно верхнее.
    pub menus: Vec<(Page, usize)>,
    /// На сколько записей журнал отлистан назад.
    pub scroll: usize,
    pub big_map: bool,
    toast: Option<(String, Duration)>,
    /// Старатель погиб.
    pub over: bool,
}

/// Чего хочет игрок от самой программы.
#[derive(Debug, PartialEq, Eq)]
pub enum Wish {
    Continue,
    Quit,
    NewGame,
}

impl App {
    pub fn new(game: Game) -> App {
        App { game, menus: Vec::new(), scroll: 0, big_map: false, toast: None, over: false }
    }

    /// Прежняя партия начинается с паузы: скорость могла остаться большой.
    pub fn resumed(game: Game) -> App {
        let mut app = App::new(game);
        app.game.paused = true;
        app.say("С возвращением. Пробел – продолжить");
        app
    }

    pub fn toast(&self) -> Option<&str> {
        self.toast.as_ref().map(|(text, _)| text.as_str())
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), TOAST));
    }

    pub fn advance(&mut self, real: Duration) {
        if self.over {
            return;
        }
        if let Some((_, left)) = &mut self.toast {
            *left = left.saturating_sub(real);
            if left.is_zero() {
                self.toast = None;
            }
        }
        self.over = !self.game.advance(real);
    }

    pub fn press(&mut self, key: KeyCode) -> Wish {
        if self.over {
            return match key {
                KeyCode::Char('q' | 'й') | KeyCode::Esc => Wish::Quit,
                KeyCode::Enter => Wish::NewGame,
                _ => Wish::Continue,
            };
        }
        match key {
            KeyCode::Char(' ') => self.game.paused = !self.game.paused,
            KeyCode::Char(digit @ '1'..='5') => {
                self.game.speed = digit as usize - '1' as usize;
                self.game.paused = false;
            }
            KeyCode::Char('+' | '=') => self.game.speed = (self.game.speed + 1).min(SPEEDS.len() - 1),
            KeyCode::Char('-') => self.game.speed = self.game.speed.saturating_sub(1),
            _ if !self.menus.is_empty() => self.press_in_menu(key),
            // Буквы русские, рядом – латинские на случай другой раскладки.
            KeyCode::Char('п' | 'П' | 'p' | 'р') => self.open(Page::Ships),
            KeyCode::Char('м' | 'М' | 'm') => self.open(Page::Module),
            KeyCode::Char('ц' | 'Ц' | 'c' | 'с') => self.open(Page::Ceres),
            KeyCode::Char('т' | 'Т' | 't') => self.open(Page::Telescope),
            KeyCode::Char('к' | 'К' | 'k') => self.big_map = !self.big_map,
            KeyCode::Char('?' | 'h' | ',') | KeyCode::F(1) => self.open(Page::Help),
            KeyCode::Up => self.scroll_by(1),
            KeyCode::PageUp => self.scroll_by(10),
            KeyCode::Down => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_sub(10),
            KeyCode::End | KeyCode::Esc => {
                self.scroll = 0;
                self.big_map = false;
            }
            KeyCode::Char('q' | 'й' | 'Q' | 'Й') => return Wish::Quit,
            _ => {}
        }
        Wish::Continue
    }

    fn scroll_by(&mut self, entries: usize) {
        let last = self.game.journal.entries().len().saturating_sub(1);
        self.scroll = (self.scroll + entries).min(last);
    }

    fn open(&mut self, page: Page) {
        self.menus.push((page, 0));
    }

    fn press_in_menu(&mut self, key: KeyCode) {
        let Some((page, selected)) = self.menus.last().cloned() else { return };
        let menu = menu::build(&page, &self.game);
        let last = menu.items.len().saturating_sub(1);
        let selected = selected.min(last);
        let target = match key {
            KeyCode::Up => selected.checked_sub(1).unwrap_or(last),
            KeyCode::Down => {
                if selected == last {
                    0
                } else {
                    selected + 1
                }
            }
            KeyCode::PageUp => selected.saturating_sub(10),
            KeyCode::PageDown => (selected + 10).min(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Left => {
                self.menus.pop();
                return;
            }
            KeyCode::Char('q' | 'й') => {
                self.menus.clear();
                return;
            }
            KeyCode::Enter | KeyCode::Right => {
                if let Some(item) = menu.items.get(selected) {
                    self.choose(item.choice.clone());
                }
                return;
            }
            _ => selected,
        };
        if let Some(top) = self.menus.last_mut() {
            top.1 = target;
        }
    }

    fn choose(&mut self, choice: Choice) {
        match choice {
            Choice::Open(page) => self.open(page),
            Choice::Close => self.menus.clear(),
            Choice::Do(command) => {
                if self.command(command) {
                    self.menus.clear();
                }
            }
            Choice::Tweak(command) => {
                self.command(command);
            }
        }
    }

    fn command(&mut self, command: Command) -> bool {
        let done = match &command {
            Command::Order { .. } | Command::Cancel { .. } | Command::Dump { .. } => "Приказ отправлен",
            Command::Observe(_) => "Телескоп наводится",
            Command::Print(_) => "Принтер загудел",
            _ => "Сделано",
        };
        match self.game.execute(command) {
            Ok(()) => {
                self.say(done);
                true
            }
            Err(why) => {
                self.say(refusal(why));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::{Destination, Location, Look, Order, Processor};

    fn app() -> App {
        App::new(Game::new(812))
    }

    /// Нажимает клавиши подряд: `v` вниз, `>` ввод, `<` назад, остальное – как есть.
    fn type_keys(app: &mut App, keys: &str) -> Wish {
        let mut wish = Wish::Continue;
        for key in keys.chars() {
            wish = app.press(match key {
                'v' => KeyCode::Down,
                '>' => KeyCode::Enter,
                '<' => KeyCode::Esc,
                other => KeyCode::Char(other),
            });
        }
        wish
    }

    /// Выбирает в открытом меню пункт, в котором есть этот текст.
    fn pick(app: &mut App, text: &str) {
        let (page, _) = app.menus.last().expect("меню открыто").clone();
        let menu = menu::build(&page, &app.game);
        let index = menu.items.iter().position(|item| item.label.contains(text));
        let index = index.unwrap_or_else(|| {
            panic!("нет «{text}» среди {:?}", menu.items.iter().map(|item| &item.label).collect::<Vec<_>>())
        });
        app.menus.last_mut().unwrap().1 = index;
        app.press(KeyCode::Enter);
    }

    #[test]
    fn water_can_be_ordered_from_the_keyboard() {
        let mut app = app();
        type_keys(&mut app, "п");
        for text in ["YOLO812", "Добывать", "дом", "Вода", "5 т", "Домой, и так по кругу", "Выполнять"]
        {
            pick(&mut app, text);
        }
        assert!(app.menus.is_empty());
        let task = app.game.view().ships[1].report.task.clone().unwrap();
        assert!(task.repeat && matches!(task.order, Order::Mine { .. }), "{task:?}");
        assert_eq!(app.toast(), Some("Приказ отправлен"));
    }

    #[test]
    fn module_can_be_sent_to_ceres() {
        let mut app = app();
        type_keys(&mut app, "м");
        for text in ["Лететь", "На Цереру", "Выполнять"] {
            pick(&mut app, text);
        }
        app.game.speed = 2;
        app.advance(Duration::from_secs(1));
        assert!(matches!(app.game.view().module().report.location, Location::Flying(_)));
    }

    #[test]
    fn telescope_processor_and_shop_work_from_the_keyboard() {
        let mut app = app();
        type_keys(&mut app, "т");
        pick(&mut app, "Обзор неба");
        assert_eq!(app.game.view().base.telescope.unwrap().look, Look::Survey);

        type_keys(&mut app, "м");
        pick(&mut app, "→ горючее");
        assert_eq!(app.game.view().base.processor, Processor::Fuel);
        assert_eq!(app.menus.len(), 1, "режим можно менять, не выходя из меню");
        type_keys(&mut app, "<ц");
        pick(&mut app, "Запчасть: бур");
        assert_eq!(app.game.view().warehouse.parts.total(), 1);

        type_keys(&mut app, "ц");
        pick(&mut app, "Новый комбайн");
        assert_eq!(app.toast(), Some("Денег не хватает. В долг Церера не даёт"));
        assert_eq!(app.menus.len(), 1, "после отказа меню остаётся");
    }

    #[test]
    fn every_page_opens_and_every_item_is_reachable() {
        // Обходит всё дерево меню: ни одна страница не падает и не пуста без объяснений.
        let app = app();
        let mut queue =
            vec![Page::Ships, Page::Module, Page::Ceres, Page::Telescope, Page::Help, Page::SellGood];
        let mut seen = 0;
        while let Some(page) = queue.pop() {
            let menu = menu::build(&page, &app.game);
            assert!(!menu.title.is_empty());
            seen += 1;
            // Все астероиды проверять незачем, хватит первых.
            for item in menu.items.iter().take(12) {
                if let Choice::Open(next) = &item.choice
                    && seen < 5000
                {
                    queue.push(next.clone());
                }
            }
        }
        assert!(seen > 100, "{seen}");
    }

    #[test]
    fn keys_control_speed_and_pause() {
        let mut app = app();
        type_keys(&mut app, "4");
        assert_eq!(app.game.speed, 3);
        type_keys(&mut app, "+++ ");
        assert_eq!((app.game.speed, app.game.paused), (4, true));
        assert_eq!(type_keys(&mut app, "q"), Wish::Quit);
    }

    #[test]
    fn resumed_game_waits_for_the_player() {
        let mut app = App::resumed(Game::new(1));
        app.advance(Duration::from_secs(10));
        assert_eq!(app.game.world.time(), 0);
        type_keys(&mut app, " ");
        app.advance(Duration::from_secs(10));
        assert_eq!(app.game.world.time(), 10);
    }

    #[test]
    fn dead_prospector_can_only_leave_or_start_again() {
        let mut app = app();
        app.over = true;
        assert_eq!(type_keys(&mut app, "п"), Wish::Continue);
        assert!(app.menus.is_empty());
        assert_eq!(type_keys(&mut app, ">"), Wish::NewGame);
    }

    #[test]
    fn destination_point_is_far_outside() {
        let app = app();
        let ship = app.game.view().ships[1].id;
        let menu = menu::build(&Page::Fly(ship), &app.game);
        let outside = menu.items.iter().any(|item| {
            matches!(&item.choice, Choice::Open(Page::Confirm(_, Order::Fly { to: Destination::Point(p) }, _))
                if p.x > world::balance::REGION_RADIUS)
        });
        assert!(outside);
    }
}
