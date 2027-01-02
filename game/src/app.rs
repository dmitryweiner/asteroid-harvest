//! Клавиши: что происходит, когда игрок их нажимает.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use ratatui::layout::Rect;
use world::{Body, Command, Defence, Gossip, HOUR, News, ProspectorId, RockId, ShipId, Time};

use crate::format;
use crate::game::{Game, Heard, SPEEDS};
use crate::input::{KeyCode, Mouse};
use crate::journal::{hidden, refusal};
use crate::menu::{self, Choice, Page};
use crate::notice::{Mood, Notice};
use crate::planets;
use crate::radar::RadarEye;
use crate::settings::Settings;
use crate::sky::SkyEye;
use crate::sound::Cue;
use crate::windows::{MapEye, Window};

/// Столько держится подсказка внизу экрана.
const TOAST: Duration = Duration::from_secs(4);

/// Номер скорости, до которой время замедляется при нападении: ×60, час проходит за минуту.
const ALARM_SPEED: usize = 2;

pub struct App {
    pub game: Game,
    /// Открытые меню: страница и выбранная строка. Видно верхнее.
    pub menus: Vec<(Page, usize)>,
    /// На сколько записей журнал отлистан назад.
    pub scroll: usize,
    /// Активное окно. Стрелки действуют на него.
    pub window: Window,
    /// Активное окно раскрыто на весь пульт.
    pub expanded: bool,
    pub eye: MapEye,
    pub sky: SkyEye,
    /// Радар открывается поверх всех окон.
    pub radar: RadarEye,
    /// Снимок астероида открывается поверх всех окон, когда телескоп закончит.
    pub picture: Option<Picture>,
    /// Снимок планеты ждёт, пока старатель закроет меню: второй раз его взять негде.
    waiting: Option<Body>,
    /// Какой корабль выбран в раскрытом окне «Корабли».
    pub ship: usize,
    /// Настоящее время без пауз: по нему движутся рисунки.
    pub clock: Duration,
    pub settings: Settings,
    /// Звук, который пора сыграть.
    pub cue: Option<Cue>,
    toast: Option<(String, Duration)>,
    /// Когда время замедлили из-за нападения.
    slowed: Option<Time>,
    /// Окно о важном. Ждёт, пока старатель закроет меню.
    notice: Option<Notice>,
    /// Отказ: открывается поверх меню.
    refused: Option<Notice>,
    /// Старатель погиб.
    pub over: bool,
    /// Где на экране то, что понимает мышь. Заполняется при рисовании.
    pub zones: RefCell<Vec<(Rect, Target)>>,
    /// Над какой клеткой мышь.
    pub pointer: Option<(u16, u16)>,
    /// На что она показывает, по прошлому кадру.
    hovered: Cell<Option<Target>>,
}

/// На что можно показать мышью.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// То же, что нажать клавишу.
    Key(KeyCode),
    /// Пункт открытого меню.
    Item(usize),
    /// Кнопка окна о важном.
    Button(usize),
    Window(Window),
    /// Заголовок окна: раскрывает и сворачивает.
    Title(Window),
    Rock(RockId),
    Ship(ShipId),
    Neighbour(ProspectorId),
    /// Место внутри меню или окна, где ничего нет.
    Nothing,
}

/// Чей снимок на экране.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    Rock(RockId),
    Body(Body),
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
        App {
            game,
            menus: Vec::new(),
            scroll: 0,
            window: Window::default(),
            expanded: false,
            eye: MapEye::default(),
            sky: SkyEye::default(),
            radar: RadarEye::default(),
            picture: None,
            waiting: None,
            ship: 0,
            clock: Duration::ZERO,
            settings: Settings::default(),
            cue: None,
            toast: None,
            slowed: None,
            notice: None,
            refused: None,
            over: false,
            zones: RefCell::default(),
            pointer: None,
            hovered: Cell::new(None),
        }
    }

    /// Прежняя партия начинается с паузы: скорость могла остаться большой.
    pub fn resumed(game: Game) -> App {
        let mut app = App::new(game);
        app.game.paused = true;
        app.say("С возвращением. Пробел – продолжить");
        app
    }

    /// Новая жизнь с прежними настройками.
    pub fn start_again(&mut self, game: Game) {
        let settings = self.settings;
        *self = App::new(game);
        self.settings = settings;
    }

    pub fn toast(&self) -> Option<&str> {
        self.toast.as_ref().map(|(text, _)| text.as_str())
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), TOAST));
    }

    /// Окно, которое сейчас на экране.
    pub fn notice(&self) -> Option<&Notice> {
        let calm = self.menus.is_empty() && !self.over;
        self.refused.as_ref().or(self.notice.as_ref().filter(|_| calm))
    }

    fn announce(&mut self, notice: Notice) {
        match &mut self.notice {
            Some(open) => open.join(notice),
            None => self.notice = Some(notice),
        }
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
        if !self.game.paused {
            self.clock += real;
        }
        self.radar.advance(real, self.game.paused);
        self.over = !self.game.advance(real);
        self.hear();
    }

    /// Разбирает, что случилось в мире.
    fn hear(&mut self) {
        for heard in self.game.take_heard() {
            if let Heard::News(News::Neighbour { what: Gossip::Gave | Gossip::Thanks { .. }, .. }) = heard
                && self.notice.as_ref().is_some_and(|notice| notice.mood == Mood::Question)
            {
                // Отвечать уже не на что.
                self.notice = None;
            }
            if let Heard::News(news) = &heard
                && self.settings.windows
                && let Some(notice) = Notice::of(&self.game.view(), self.game.world.time(), news)
            {
                self.announce(notice);
            }
            if let Heard::News(
                News::StrangerSeen { .. } | News::StrangerBrakes { .. } | News::Ambushed { .. },
            ) = heard
            {
                self.slow_down();
            }
            let unheard =
                matches!(heard, Heard::Chatter(source, text) if hidden(&self.settings, source, text));
            if let Some(cue) = Cue::of(&heard).filter(|_| !unheard) {
                self.sound(cue);
            }
            if let Heard::News(News::BodySeen { body }) = heard {
                self.waiting = Some(body);
                if !self.menus.is_empty() || self.radar.open {
                    self.say(format!("{} в кадре. Снимок откроется, когда закончите", planets::name(body)));
                }
            }
            if let Heard::News(News::RockSeen { rock } | News::SpectrumTaken { rock, .. }) = heard {
                if self.menus.is_empty() && !self.radar.open {
                    self.picture = Some(Picture::Rock(rock));
                } else {
                    // Не отбираем экран у того, кто занят.
                    self.say(format!("Снимок {} готов, он в меню астероида: T", format::rock(rock)));
                }
            }
        }
        if self.menus.is_empty()
            && !self.radar.open
            && let Some(body) = self.waiting.take()
        {
            self.picture = Some(Picture::Body(body));
        }
        // Камень мог уйти из области и из каталога, пока на него смотрели.
        if matches!(self.picture, Some(Picture::Rock(rock)) if self.game.view().rock(rock).is_none()) {
            self.picture = None;
        }
    }

    /// На ×3600 час до абордажа проходит за секунду. За одно нападение – один раз: дальше решает старатель.
    fn slow_down(&mut self) {
        let now = self.game.world.time();
        if !self.settings.slow_down || self.slowed.is_some_and(|before| now - before < HOUR) {
            return;
        }
        self.slowed = Some(now);
        if self.game.speed > ALARM_SPEED {
            self.game.speed = ALARM_SPEED;
            self.say(format!(
                "Нападение! Время замедлено до ×{}. B защита  Пробел пауза",
                SPEEDS[ALARM_SPEED]
            ));
        }
    }

    pub fn press(&mut self, key: KeyCode) -> Wish {
        let key = match key {
            KeyCode::Char(letter) => KeyCode::Char(latin(letter)),
            other => other,
        };
        if self.over {
            return match key {
                KeyCode::Char('q') | KeyCode::Esc => Wish::Quit,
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
            _ if self.notice().is_some() => return self.press_in_notice(key),
            _ if !self.menus.is_empty() => self.press_in_menu(key),
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') if self.picture.is_some() => {
                self.picture = None;
            }
            // Остальные клавиши закрывают снимок и работают как обычно.
            _ if self.picture.take().is_some() => return self.press(key),
            KeyCode::Char('s') => {
                self.open(Page::Ships);
                // Корабль, который на экране, открывается сразу.
                if self.watching_ships() {
                    self.open(Page::Ship(self.game.view().ships[self.ship].id));
                }
            }
            KeyCode::Char('m') => self.open(Page::Module),
            KeyCode::Char('c') => self.open(Page::Ceres),
            KeyCode::Char('n') => self.open(Page::Neighbours),
            KeyCode::Char('b') => {
                self.open(Page::Defence);
                // В бою курсор сразу на боевых приказах.
                if self.game.view().raid.is_some()
                    && let Some(top) = self.menus.last_mut()
                {
                    top.1 = menu::FIRST_BATTLE_ITEM;
                }
            }
            KeyCode::Char('t') => {
                self.open(Page::Telescope);
                // То, что в прицеле, открывается сразу, а Esc ведёт к полному списку.
                if self.window == Window::Telescope
                    && !self.radar.open
                    && let Some(thing) = self.sky.aimed(&self.game.view())
                {
                    if let Some(rock) = thing.rock {
                        self.open(Page::LookAt(rock));
                    } else if let Some(body) = thing.body.filter(|_| self.sky.is_turned()) {
                        self.open(Page::Bodies);
                        if let Some(top) = self.menus.last_mut() {
                            top.1 = Body::ALL.iter().position(|one| *one == body).unwrap_or(0);
                        }
                    }
                }
            }
            KeyCode::Char('o') => self.open(Page::Settings),
            KeyCode::Char('?') | KeyCode::F(1) => self.open(Page::Help),
            KeyCode::Char('q') => return Wish::Quit,
            KeyCode::Char('r') => self.radar.open = !self.radar.open,
            _ if self.radar.open => match key {
                KeyCode::Char('+' | '=') => self.radar.closer(),
                KeyCode::Char('-') => self.radar.farther(),
                KeyCode::Esc | KeyCode::Enter | KeyCode::Tab => self.radar.open = false,
                _ => {}
            },
            KeyCode::Up | KeyCode::Down if self.watching_ships() => {
                // Кораблей всегда хотя бы один: модуль.
                let count = self.game.view().ships.len();
                let step = if key == KeyCode::Down { 1 } else { count - 1 };
                self.ship = (self.ship + step) % count;
            }
            KeyCode::Tab => self.window = self.window.next(),
            KeyCode::BackTab => self.window = self.window.previous(),
            KeyCode::Enter => self.expanded = !self.expanded,
            KeyCode::Esc => self.expanded = false,
            _ if self.window == Window::Telescope && self.press_in_telescope(key) => {}
            // Из других окон масштаб меняется у карты, выбирать её для этого незачем.
            KeyCode::Char('+' | '=') => self.eye.closer(),
            KeyCode::Char('-') => self.eye.farther(),
            _ if self.window == Window::Map => self.press_in_map(key),
            _ if self.window == Window::Journal => self.press_in_journal(key),
            _ => {}
        }
        Wish::Continue
    }

    /// Чужая клавиша закрывает окно и работает как обычно.
    fn press_in_notice(&mut self, key: KeyCode) -> Wish {
        let slot = if self.refused.is_some() { &mut self.refused } else { &mut self.notice };
        let Some(notice) = slot else { return Wish::Continue };
        match key {
            KeyCode::Left | KeyCode::BackTab => notice.turn(notice.buttons.len() - 1),
            KeyCode::Right | KeyCode::Tab => notice.turn(1),
            KeyCode::Esc | KeyCode::Backspace => *slot = None,
            KeyCode::Enter => {
                let page = notice.buttons[notice.selected].page.clone();
                *slot = None;
                if let Some(page) = page {
                    self.picture = None;
                    self.open(page);
                }
            }
            _ => {
                *slot = None;
                return self.press(key);
            }
        }
        Wish::Continue
    }

    /// Что под этой клеткой. Верхнее рисуется последним.
    pub fn target(&self, x: u16, y: u16) -> Option<Target> {
        let zones = self.zones.borrow();
        zones.iter().rev().find(|(zone, _)| zone.contains((x, y).into())).map(|(_, target)| *target)
    }

    /// Показывает ли мышь сюда.
    pub fn points_at(&self, target: Target) -> bool {
        self.hovered.get() == Some(target)
    }

    /// Новый кадр: места на экране запишутся заново.
    pub fn begin_frame(&self) {
        self.hovered.set(self.pointer.and_then(|(x, y)| self.target(x, y)));
        self.zones.borrow_mut().clear();
    }

    pub fn point(&mut self, mouse: Mouse) -> Wish {
        match mouse {
            Mouse::Move(x, y) => self.pointer = Some((x, y)),
            Mouse::Back => return self.press(KeyCode::Esc),
            Mouse::Click(x, y) => {
                self.pointer = Some((x, y));
                if let Some(target) = self.target(x, y) {
                    return self.click(target);
                }
            }
            Mouse::Wheel { x, y, up } => self.wheel(x, y, up),
        }
        Wish::Continue
    }

    fn click(&mut self, target: Target) -> Wish {
        match target {
            Target::Key(key) => return self.press(key),
            Target::Item(index) => {
                if let Some(top) = self.menus.last_mut() {
                    top.1 = index;
                    return self.press(KeyCode::Enter);
                }
            }
            Target::Button(index) => {
                if let Some(notice) = self.refused.as_mut().or(self.notice.as_mut()) {
                    notice.selected = index.min(notice.buttons.len() - 1);
                    return self.press(KeyCode::Enter);
                }
            }
            Target::Window(window) => self.window = window,
            Target::Title(window) => {
                self.expanded = !self.expanded;
                self.window = window;
            }
            Target::Rock(rock) => self.open(Page::LookAt(rock)),
            Target::Ship(ship) => {
                let module = self.game.view().module().id == ship;
                self.open(if module { Page::Module } else { Page::Ship(ship) });
            }
            Target::Neighbour(who) => self.open(Page::Neighbour(who)),
            Target::Nothing => {}
        }
        Wish::Continue
    }

    /// Колесо листает меню и журнал, а у карты, телескопа и радара меняет масштаб.
    fn wheel(&mut self, x: u16, y: u16, up: bool) {
        if self.over || self.notice().is_some() {
            return;
        }
        let zoom = KeyCode::Char(if up { '+' } else { '-' });
        let arrow = if up { KeyCode::Up } else { KeyCode::Down };
        if !self.menus.is_empty() {
            self.press_in_menu(arrow);
        } else if self.radar.open {
            self.press(zoom);
        } else if self.picture.is_none() {
            let under = self.zones.borrow().iter().rev().find_map(|(zone, target)| match target {
                Target::Window(window) if zone.contains((x, y).into()) => Some(*window),
                _ => None,
            });
            match under {
                Some(Window::Journal) => self.press_in_journal(arrow),
                Some(Window::Map) if up => self.eye.closer(),
                Some(Window::Map) => self.eye.farther(),
                Some(Window::Telescope) => {
                    self.press_in_telescope(zoom);
                }
                Some(Window::Ships) | None => {}
            }
        }
    }

    /// Из нескольких звуков за кадр остаётся самый важный.
    fn sound(&mut self, cue: Cue) {
        if cue.allowed(self.settings.volume) {
            self.cue = self.cue.max(Some(cue));
        }
    }

    fn watching_ships(&self) -> bool {
        self.window == Window::Ships && self.expanded && !self.radar.open
    }

    /// Возвращает `false`, если клавиша не для телескопа.
    fn press_in_telescope(&mut self, key: KeyCode) -> bool {
        let (right, up) = match key {
            KeyCode::Left => (-1, 0),
            KeyCode::Right => (1, 0),
            KeyCode::Up => (0, 1),
            KeyCode::Down => (0, -1),
            KeyCode::Char('+' | '=') => {
                self.sky.closer(&self.game.view());
                return true;
            }
            KeyCode::Char('-') => {
                self.sky.farther();
                return true;
            }
            KeyCode::Home | KeyCode::Char('0') => {
                self.sky.reset();
                return true;
            }
            _ => return false,
        };
        self.sky.shift(&self.game.view(), right, up);
        true
    }

    fn press_in_map(&mut self, key: KeyCode) {
        let (right, up) = match key {
            KeyCode::Left => (-1, 0),
            KeyCode::Right => (1, 0),
            KeyCode::Up => (0, 1),
            KeyCode::Down => (0, -1),
            KeyCode::Home | KeyCode::Char('0') => return self.eye.go_home(),
            _ => return,
        };
        self.eye.shift(self.game.view().module().place, right, up);
    }

    fn press_in_journal(&mut self, key: KeyCode) {
        match key {
            KeyCode::Up => self.scroll_by(1),
            KeyCode::PageUp => self.scroll_by(10),
            KeyCode::Down => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_sub(10),
            KeyCode::End => self.scroll = 0,
            _ => {}
        }
    }

    fn scroll_by(&mut self, entries: usize) {
        let last = self.game.journal.visible(&self.settings).len().saturating_sub(1);
        self.scroll = (self.scroll + entries).min(last);
    }

    fn open(&mut self, page: Page) {
        self.menus.push((page, 0));
    }

    fn press_in_menu(&mut self, key: KeyCode) {
        let Some((page, selected)) = self.menus.last().cloned() else { return };
        let menu = menu::build(&page, &self.game, &self.settings);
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
            KeyCode::Char('q') => {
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
            Choice::Turn(page) => {
                if let Some(top) = self.menus.last_mut() {
                    top.0 = page;
                }
            }
            Choice::Return(page) => {
                self.menus.pop();
                if let Some(top) = self.menus.last_mut() {
                    top.0 = page;
                }
            }
            Choice::Close => self.menus.clear(),
            Choice::Do(command) => {
                if self.command(command) {
                    self.menus.clear();
                }
            }
            Choice::Tweak(command) => {
                self.command(command);
            }
            Choice::Apply(command) => {
                if self.command(command) {
                    self.menus.pop();
                }
            }
            Choice::Show(rock) => {
                self.menus.clear();
                self.radar.open = false;
                self.picture = Some(Picture::Rock(rock));
            }
            Choice::Explain(text) => self.say(text),
            Choice::Switch(what) => {
                self.settings.switch(what);
                // Записей на экране стало больше или меньше: прежнее место уже не то.
                self.scroll = 0;
            }
        }
    }

    fn command(&mut self, command: Command) -> bool {
        // В бою окна мешали бы: там ответ только внизу экрана.
        let fighting = matches!(command, Command::Defend(_));
        let done = match &command {
            Command::Order { .. }
            | Command::Cancel { .. }
            | Command::Dump { .. }
            | Command::Lighten { .. } => "Приказ отправлен",
            Command::Observe(_) => "Телескоп наводится",
            Command::Print(_) | Command::CastSlugs => "Принтер загудел",
            Command::Defend(Defence::Confirm) => "Огонь разрешён",
            Command::Defend(Defence::Laser | Defence::Slug) => "Огонь",
            Command::Defend(Defence::Yield) => "Груз отдан",
            Command::CallForHelp => "Сигнал подан",
            Command::Borrow { .. } => "Сосед согласился",
            Command::Decline { .. } => "Сосед всё понял",
            _ => "Сделано",
        };
        match self.game.execute(command) {
            Ok(()) => {
                self.say(done);
                true
            }
            Err(why) => {
                self.say(refusal(why));
                if self.settings.windows && !fighting {
                    self.refused = Some(Notice::refusal(refusal(why)));
                }
                self.sound(Cue::Refused);
                false
            }
        }
    }
}

/// Буква, которая написана на той же клавише в английской раскладке: русскую можно не переключать.
fn latin(letter: char) -> char {
    let letter = letter.to_lowercase().next().unwrap_or(letter);
    match letter {
        'ы' => 's',
        'ь' => 'm',
        'с' => 'c',
        'т' => 'n',
        'е' => 't',
        'й' => 'q',
        'к' => 'r',
        'щ' => 'o',
        'и' => 'b',
        // Клавиша «?» без Shift, в обеих раскладках.
        '/' | '.' => '?',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Volume;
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
        let menu = menu::build(&page, &app.game, &app.settings);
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
        type_keys(&mut app, "s");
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
    fn cargo_on_ceres_is_picked_line_by_line() {
        let mut app = app();
        type_keys(&mut app, "c");
        for _ in 0..2 {
            type_keys(&mut app, "<c");
            pick(&mut app, "Запчасть: бур");
        }
        type_keys(&mut app, "c");
        pick(&mut app, "Купить кислород");
        pick(&mut app, "5 т");
        type_keys(&mut app, "s");
        for text in ["YOLO812", "Забрать заказ", "Забрать выбранное"] {
            pick(&mut app, text);
        }
        assert_eq!(app.toast(), Some("Сначала отметьте, что забрать"));
        for text in ["кислород", "2 т", "бур"] {
            pick(&mut app, text);
        }
        assert_eq!(app.menus.len(), 3, "выбор остаётся на той же странице");
        for text in ["Забрать выбранное, 2", "Выполнять"] {
            pick(&mut app, text);
        }
        let task = app.game.view().ships[1].report.task.clone().unwrap();
        let Order::CollectSome(pick) = task.order else { panic!("{task:?}") };
        assert_eq!(pick.goods[world::Good::Oxygen], world::Mass::tons(2));
        assert_eq!((pick.goods.total(), pick.parts.total()), (world::Mass::tons(2), 1));
    }

    #[test]
    fn fuel_poured_by_mistake_goes_back() {
        let mut app = app();
        let before = app.game.view().module().report.hold.clone();
        type_keys(&mut app, "s");
        for text in ["YOLO812", "Заправить", "20 т"] {
            pick(&mut app, text);
        }
        assert!(app.game.view().module().report.hold != before);
        type_keys(&mut app, "s");
        for text in ["YOLO812", "Слить горючее", "Всё"] {
            pick(&mut app, text);
        }
        assert_eq!(app.game.view().module().report.hold, before);
        type_keys(&mut app, "s");
        pick(&mut app, "YOLO812");
        let (page, _) = app.menus.last().unwrap().clone();
        let menu = menu::build(&page, &app.game, &app.settings);
        assert!(!menu.items.iter().any(|item| item.label.contains("Слить")), "сливать больше нечего");
    }

    #[test]
    fn departed_ship_can_be_called_back() {
        let mut app = app();
        type_keys(&mut app, "s");
        for text in ["YOLO812", "Лететь", "На Цереру", "Выполнять"] {
            pick(&mut app, text);
        }
        app.game.speed = 2;
        app.advance(Duration::from_secs(5));
        type_keys(&mut app, "s");
        pick(&mut app, "YOLO812");
        pick(&mut app, "Вернуться назад (передумать можно 3");
        app.game.speed = 3;
        app.advance(Duration::from_secs(5));
        assert_eq!(app.game.view().ships[1].report.location, app.game.view().module().report.location);
    }

    #[test]
    fn parts_and_cargo_are_handed_over_from_the_keyboard() {
        let mut app = app();
        type_keys(&mut app, "m");
        for text in ["Перегрузить на YOLO812", "Метан", "2 т"] {
            pick(&mut app, text);
        }
        assert_eq!(app.game.view().ships[1].report.hold[world::Good::Methane], world::Mass::tons(2));
        assert_eq!(app.menus.len(), 2, "можно сразу перегрузить что-нибудь ещё");
        app.menus.clear();
        type_keys(&mut app, "s");
        for text in ["YOLO812", "Перегрузить на модуль", "Метан", "Всё"] {
            pick(&mut app, text);
        }
        assert!(app.game.view().ships[1].report.hold.is_empty());
    }

    #[test]
    fn module_can_be_sent_to_ceres() {
        let mut app = app();
        type_keys(&mut app, "m");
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
        type_keys(&mut app, "t");
        pick(&mut app, "Обзор неба");
        assert_eq!(app.game.view().base.telescope.unwrap().look, Look::Survey);

        type_keys(&mut app, "m");
        pick(&mut app, "→ горючее");
        assert_eq!(app.game.view().base.processor, Processor::Fuel);
        assert_eq!(app.menus.len(), 1, "режим можно менять, не выходя из меню");
        type_keys(&mut app, "<c");
        pick(&mut app, "Запчасть: бур");
        assert_eq!(app.game.view().warehouse.parts.total(), 1);

        type_keys(&mut app, "c");
        pick(&mut app, "Новый комбайн");
        assert_eq!(app.toast(), Some("Денег не хватает. В долг Церера не даёт"));
        assert_eq!(app.menus.len(), 1, "после отказа меню остаётся");
    }

    #[test]
    fn every_page_opens_and_every_item_is_reachable() {
        // Обходит всё дерево меню: ни одна страница не падает и не пуста без объяснений.
        let app = app();
        let mut queue = vec![
            Page::Ships,
            Page::Module,
            Page::Ceres,
            Page::Telescope,
            Page::Help,
            Page::SellGood,
            Page::ThrowGood,
            Page::Defence,
        ];
        let mut seen = 0;
        while let Some(page) = queue.pop() {
            let menu = menu::build(&page, &app.game, &app.settings);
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
    fn chatter_is_switched_off_from_the_keyboard() {
        let mut app = app();
        type_keys(&mut app, "o");
        pick(&mut app, "эфире");
        assert!(app.settings.ether && !app.settings.ceres, "сначала болтовни нет");
        assert_eq!(app.menus.len(), 1, "настройки остаются открытыми");
        pick(&mut app, "эфире");
        assert!(!app.settings.ether);
    }

    #[test]
    fn keys_control_speed_and_pause() {
        let mut app = app();
        type_keys(&mut app, "4");
        assert_eq!(app.game.speed, 3);
        type_keys(&mut app, "5 ");
        assert_eq!((app.game.speed, app.game.paused), (4, true));
        assert_eq!(type_keys(&mut app, "q"), Wish::Quit);
    }

    #[test]
    fn russian_layout_works_the_same() {
        for (russian, english) in
            ["ы", "ь", "с", "е", "щ", "Ы"].into_iter().zip(["s", "m", "c", "t", "o", "s"])
        {
            let (mut one, mut other) = (app(), app());
            type_keys(&mut one, russian);
            type_keys(&mut other, english);
            assert_eq!(one.menus.len(), 1);
            assert_eq!(one.menus, other.menus);
        }
        assert_eq!(type_keys(&mut app(), "й"), Wish::Quit);
    }

    #[test]
    fn arrows_act_on_the_active_window() {
        let mut app = app();
        let home = app.game.view().module().place;
        app.press(KeyCode::Up);
        assert_eq!((app.scroll, app.eye.center(home)), (1, home));
        app.press(KeyCode::Tab);
        assert_eq!(app.window, Window::Map);
        app.press(KeyCode::Up);
        assert_eq!(app.scroll, 1);
        assert!(app.eye.center(home).y > home.y);
        type_keys(&mut app, "0");
        assert_eq!(app.eye.center(home), home);
        app.press(KeyCode::BackTab);
        assert_eq!(app.window, Window::Journal);
    }

    #[test]
    fn aimed_rock_opens_at_once() {
        let mut app = app();
        app.window = Window::Telescope;
        // Обводим небо, пока в прицел не попадёт астероид.
        for step in 0..200 {
            app.press(if step % 41 == 0 { KeyCode::Up } else { KeyCode::Right });
            if app.sky.aimed(&app.game.view()).is_some_and(|thing| thing.rock.is_some()) {
                break;
            }
        }
        let rock = app.sky.aimed(&app.game.view()).unwrap().rock.expect("в прицеле астероид");
        type_keys(&mut app, "t");
        assert_eq!(app.menus.last().unwrap().0, Page::LookAt(rock));
        pick(&mut app, "Уточнить место");
        assert_eq!(app.game.view().base.telescope.unwrap().look, Look::Visible(rock));
    }

    #[test]
    fn picture_opens_when_the_telescope_is_done() {
        let mut app = app();
        let rock = app.game.view().rocks[1].chart.rock;
        let look = |app: &mut App| {
            app.game.execute(Command::Observe(Look::Visible(rock))).unwrap();
            app.game.speed = 4;
            app.advance(Duration::from_secs(3));
        };
        look(&mut app);
        assert_eq!(app.picture, Some(Picture::Rock(rock)));
        app.press(KeyCode::Esc);
        assert_eq!(app.picture, None);

        // Занятому – только подсказка, а снимок ждёт в меню.
        type_keys(&mut app, "m");
        look(&mut app);
        assert_eq!((app.picture, app.menus.len()), (None, 1));
        assert!(app.toast().unwrap().contains("Снимок"));
        app.menus = vec![(Page::LookAt(rock), 0)];
        pick(&mut app, "Посмотреть снимок");
        assert_eq!(app.picture, Some(Picture::Rock(rock)));

        // Чужая клавиша закрывает снимок и делает своё дело.
        type_keys(&mut app, "s");
        assert_eq!((app.picture, app.menus.len()), (None, 1));
    }

    #[test]
    fn planets_are_admired_from_the_keyboard() {
        let mut app = app();
        type_keys(&mut app, "t");
        pick(&mut app, "Просто посмотреть");
        pick(&mut app, "Земля");
        assert_eq!(app.game.view().base.telescope.unwrap().look, Look::Body(Body::Earth));
        app.game.speed = 4;
        app.advance(Duration::from_secs(1));
        assert_eq!(app.picture, Some(Picture::Body(Body::Earth)));
        assert!(app.game.journal.entries().iter().any(|entry| entry.text.starts_with("Земля. ")));

        // Занятому снимок не мешает, но и не теряется.
        app.press(KeyCode::Esc);
        app.game.execute(Command::Observe(Look::Body(Body::Saturn))).unwrap();
        type_keys(&mut app, "m");
        app.advance(Duration::from_secs(1));
        assert_eq!(app.picture, None);
        app.press(KeyCode::Esc);
        app.advance(Duration::ZERO);
        assert_eq!(app.picture, Some(Picture::Body(Body::Saturn)));
    }

    #[test]
    fn planet_behind_the_sun_is_explained() {
        let mut app = app();
        // Без кислорода столько не прожить, поэтому просто переводим часы у сохранения.
        let mut save = serde_json::to_value(&app.game).unwrap();
        save["world"]["time"] = (355 * world::DAY).into();
        app.game = serde_json::from_value(save).unwrap();
        type_keys(&mut app, "t");
        pick(&mut app, "Просто посмотреть");
        let menu = menu::build(&Page::Bodies, &app.game, &app.settings);
        assert!(menu.items[3].label.contains("рядом Солнце, покажется через"), "{}", menu.items[3].label);
        pick(&mut app, "Земля");
        assert!(app.toast().unwrap().contains("почти на Солнце"));
        assert!(app.game.view().base.telescope.is_none());
    }

    #[test]
    fn t_opens_the_aimed_planet_only_if_the_telescope_was_turned() {
        let mut app = app();
        app.window = Window::Telescope;
        type_keys(&mut app, "t");
        assert_eq!(app.menus.len(), 1, "сам телескоп смотрит на Цереру, а нужен список");
        app.menus.clear();
        for key in [KeyCode::Right, KeyCode::Left] {
            app.press(key);
        }
        type_keys(&mut app, "t");
        assert_eq!(app.menus.last(), Some(&(Page::Bodies, 0)));
    }

    #[test]
    fn events_are_heard_unless_switched_off() {
        let departure = |volume| {
            let mut app = app();
            app.settings.volume = volume;
            let ship = app.game.view().ships[1].id;
            let order = Order::Fly { to: Destination::Ceres };
            app.game.execute(Command::Order { ship, order, repeat: false, drive: None }).unwrap();
            app.game.speed = 2;
            app.advance(Duration::from_secs(1));
            app.cue
        };
        assert_eq!(departure(Volume::All), Some(Cue::Launch), "из всех звуков – самый важный");
        assert_eq!(departure(Volume::Alarms), None);
        assert_eq!(departure(Volume::Silence), None);
    }

    #[test]
    fn hidden_chatter_is_silent() {
        let loudest = |ether, ceres| {
            let mut app = app();
            // Мир без соседей и города: слышна только болтовня.
            app.game.world = world::World::new(812);
            (app.settings.ether, app.settings.ceres) = (ether, ceres);
            app.game.speed = 4;
            app.advance(Duration::from_secs(24 * 20));
            app.cue
        };
        assert_eq!(loudest(true, true), Some(Cue::Announcement));
        assert_eq!(loudest(true, false), Some(Cue::Static));
        assert_eq!(loudest(false, false), None);
    }

    #[test]
    fn plus_and_minus_belong_to_the_open_window() {
        let mut app = app();
        let (map, sky, radar) = (app.eye.radius(), app.sky.field(), app.radar.range());
        type_keys(&mut app, "+");
        assert!(app.eye.radius() < map && app.sky.field() == sky);
        app.window = Window::Telescope;
        type_keys(&mut app, "+");
        assert!(app.sky.field() < sky);
        type_keys(&mut app, "r-");
        assert!(app.radar.open && app.radar.range() > radar);
        type_keys(&mut app, "<");
        assert!(!app.radar.open);
    }

    #[test]
    fn enter_expands_the_window_and_escape_folds_it() {
        let mut app = app();
        type_keys(&mut app, ">");
        assert!(app.expanded);
        app.press(KeyCode::Tab);
        assert!(app.expanded, "в раскрытом виде Tab листает окна");
        type_keys(&mut app, "<");
        assert!(!app.expanded);
    }

    #[test]
    fn arrows_choose_the_ship_in_the_expanded_window() {
        let mut app = app();
        app.window = Window::Ships;
        type_keys(&mut app, "v");
        assert_eq!(app.ship, 0, "в свёрнутом окне выбирать нечего");
        type_keys(&mut app, ">v");
        assert_eq!(app.ship, 1);
        type_keys(&mut app, "s");
        let harvester = app.game.view().ships[1].id;
        assert_eq!(app.menus.last().unwrap().0, Page::Ship(harvester));
        type_keys(&mut app, "<<vv");
        assert_eq!(app.ship, 1, "список замкнут");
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

    /// Партия, в которой пираты уже тормозят.
    fn raided() -> App {
        let mut app = app();
        app.game.world.rehearse_raid(crate::game::ME, 2 * world::HOUR);
        type_keys(&mut app, "4");
        app.advance(Duration::from_secs(9));
        assert!(app.game.view().raid.is_some());
        app
    }

    #[test]
    fn battle_is_fought_from_the_keyboard() {
        let mut app = raided();
        // Та же клавиша в русской раскладке.
        type_keys(&mut app, "и>");
        assert!(app.game.view().raid.unwrap().confirmed);
        assert_eq!(app.menus.len(), 1, "меню боя остаётся открытым");
        type_keys(&mut app, "v>");
        assert_eq!(app.toast(), Some("Отсюда не достать"));
        pick(&mut app, "Отдать груз");
        assert!(app.game.view().raid.is_none() && app.menus.is_empty());
        assert!(app.game.journal.entries().iter().any(|entry| entry.source == "Пираты"));
    }

    #[test]
    fn time_slows_down_once_when_pirates_come() {
        let step = Duration::from_millis(50);
        let attacked = |slow_down| {
            let mut app = app();
            app.settings.slow_down = slow_down;
            app.game.world.rehearse_raid(crate::game::ME, 2 * HOUR);
            app.game.speed = 4;
            while app.game.view().raid.is_none() {
                app.advance(step);
            }
            app
        };
        let mut app = attacked(true);
        assert_eq!(app.game.speed, ALARM_SPEED);
        assert!(app.toast().unwrap().contains("×60"));
        assert!(app.game.view().raid.unwrap().arrive - app.game.world.time() > 50 * world::MINUTE);
        // Старатель решил иначе: второй раз за то же нападение время не трогаем.
        type_keys(&mut app, "4");
        app.advance(Duration::from_secs(1));
        assert_eq!(app.game.view().raid.unwrap().phase, world::RaidPhase::Braking);
        assert_eq!(app.game.speed, 3);

        assert_eq!(attacked(false).game.speed, 4);
    }

    #[test]
    fn slow_time_is_not_made_faster() {
        let mut app = app();
        app.game.world.rehearse_raid(crate::game::ME, 2 * HOUR);
        app.game.speed = 1;
        app.advance(Duration::from_secs(700));
        assert!(app.game.view().raid.is_some());
        assert_eq!(app.game.speed, 1);
    }

    #[test]
    fn standing_order_is_chosen_in_peace() {
        let mut app = app();
        type_keys(&mut app, "b");
        pick(&mut app, "только доложить");
        assert_eq!(app.game.view().base.guard, world::Guard::Watch);
    }

    #[test]
    fn lost_fight_ends_the_game() {
        for seed in 0..60 {
            let mut app = App::new(Game::new(seed));
            app.game.execute(Command::Guard(world::Guard::Watch)).unwrap();
            app.game.world.rehearse_raid(crate::game::ME, 2 * world::HOUR);
            app.game.speed = 4;
            app.advance(Duration::from_secs(3));
            if app.over {
                assert!(app.game.view().killed);
                assert_eq!(app.cue, Some(Cue::Death));
                return;
            }
        }
        panic!("пираты ни разу не победили");
    }

    #[test]
    fn dead_prospector_can_only_leave_or_start_again() {
        let mut app = app();
        app.over = true;
        assert_eq!(type_keys(&mut app, "s"), Wish::Continue);
        assert!(app.menus.is_empty());
        assert_eq!(type_keys(&mut app, ">"), Wish::NewGame);
    }

    #[test]
    fn bad_news_opens_a_window_that_waits_for_the_menu() {
        let mut app = app();
        let ship = app.game.view().ships[1].id;
        // Ионному без воды лететь не на чем.
        let fly = |app: &mut App| {
            let order = Order::Fly { to: Destination::Rock(app.game.view().rocks[1].chart.rock) };
            app.game.execute(Command::Order { ship, order, repeat: true, drive: None }).unwrap();
            app.game.speed = 2;
            app.advance(Duration::from_secs(1));
        };
        let mut save = serde_json::to_value(&app.game).unwrap();
        save["world"]["ships"][1]["drive"] = "Ion".into();
        app.game = serde_json::from_value(save).unwrap();
        type_keys(&mut app, "m");
        fly(&mut app);
        assert!(app.notice().is_none(), "в меню не мешаем");
        type_keys(&mut app, "<");
        assert!(app.notice().unwrap().lines[0].1.contains("Воды не хватает"));
        assert!(!app.game.paused, "время идёт");
        type_keys(&mut app, "3");
        assert!(app.notice().is_some(), "скорость можно менять");
        app.press(KeyCode::Right);
        type_keys(&mut app, ">");
        assert_eq!(app.menus.last().unwrap().0, Page::Ship(ship), "вторая кнопка ведёт к кораблю");

        app.menus.clear();
        fly(&mut app);
        type_keys(&mut app, "s");
        assert!(app.notice().is_none() && app.menus.len() == 1, "чужая клавиша закрывает окно и работает");
        app.menus.clear();
        app.settings.windows = false;
        fly(&mut app);
        assert!(app.notice().is_none());
    }

    #[test]
    fn mouse_does_what_the_keys_do() {
        use crate::screen;
        use ratatui::{Terminal, backend::TestBackend};
        let mut app = app();
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        /// Рисует кадр и щёлкает по этому тексту.
        fn click(app: &mut App, terminal: &mut Terminal<TestBackend>, text: &str) {
            terminal.draw(|frame| screen::draw(frame, app)).unwrap();
            let buffer = terminal.backend().buffer();
            let rows = (0..24).map(|y| (0..80).map(|x| buffer[(x, y)].symbol()).collect::<Vec<_>>());
            let found = rows.enumerate().find_map(|(y, row)| {
                let text: Vec<String> = text.chars().map(String::from).collect();
                let x = row.windows(text.len()).position(|part| part == text)?;
                Some((x as u16, y as u16))
            });
            let (x, y) = found.unwrap_or_else(|| panic!("нет «{text}»: {buffer:?}"));
            app.point(Mouse::Click(x, y));
        }
        click(&mut app, &mut terminal, "S корабли");
        assert_eq!(app.menus.len(), 1);
        for text in ["YOLO812  дома", "Лететь…", "На Цереру", "Выполнять"] {
            click(&mut app, &mut terminal, text);
        }
        assert!(app.menus.is_empty());
        assert!(app.game.view().ships[1].report.task.is_some());

        click(&mut app, &mut terminal, "Карта");
        assert!(app.expanded && app.window == Window::Map);
        click(&mut app, &mut terminal, "Карта");
        assert!(!app.expanded);
        click(&mut app, &mut terminal, "Добро пожаловать");
        assert_eq!(app.window, Window::Journal);
        // Подсказки внизу вернутся, когда погаснет ответ на приказ.
        app.advance(TOAST);
        click(&mut app, &mut terminal, "C Церера ");
        // Мимо меню – то же, что Esc.
        app.point(Mouse::Click(0, 3));
        assert_eq!(app.menus.len(), 1, "пока кадр не нарисован, мышь видит прошлый");
        terminal.draw(|frame| screen::draw(frame, &app)).unwrap();
        app.point(Mouse::Click(0, 3));
        assert!(app.menus.is_empty());

        // Отказ – окно с кнопкой, по ней и щёлкаем.
        click(&mut app, &mut terminal, "C Церера ");
        pick(&mut app, "Новый комбайн");
        click(&mut app, &mut terminal, "Жаль");
        assert!(app.notice().is_none() && app.menus.len() == 1);
        app.point(Mouse::Back);
        assert!(app.menus.is_empty());

        click(&mut app, &mut terminal, "×1");
        assert_eq!(app.game.speed, 1, "щелчок по скорости прибавляет её");
        click(&mut app, &mut terminal, "Сутки");
        assert!(app.game.paused);
    }

    #[test]
    fn wheel_scrolls_and_zooms_what_is_under_the_mouse() {
        use crate::screen;
        use ratatui::{Terminal, backend::TestBackend};
        let mut app = app();
        let draw = |app: &App| {
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            terminal.draw(|frame| screen::draw(frame, app)).unwrap();
        };
        draw(&app);
        let (map, sky) = (app.eye.radius(), app.sky.field());
        for (x, y) in [(60, 8), (10, 19), (10, 8)] {
            app.point(Mouse::Wheel { x, y, up: true });
        }
        assert!(app.eye.radius() < map && app.sky.field() < sky);
        assert_eq!((app.scroll, app.window), (1, Window::Journal));
        type_keys(&mut app, "t");
        app.point(Mouse::Wheel { x: 10, y: 8, up: false });
        assert_eq!(app.menus[0].1, 1);
        // Мышь над строкой её подсвечивает, но не выбирает: иначе длинный список поехал бы под рукой.
        draw(&app);
        app.point(Mouse::Move(20, 10));
        draw(&app);
        assert!(matches!(app.hovered.get(), Some(Target::Item(_))));
        assert_eq!(app.menus[0].1, 1);
    }

    #[test]
    fn destination_point_is_far_outside() {
        let app = app();
        let ship = app.game.view().ships[1].id;
        let menu = menu::build(&Page::Fly(ship), &app.game, &app.settings);
        let outside = menu.items.iter().any(|item| {
            matches!(&item.choice, Choice::Open(Page::Confirm(_, Order::Fly { to: Destination::Point(p) }, _))
                if p.x > world::balance::REGION_RADIUS)
        });
        assert!(outside);
    }
}
