//! Игра в браузере: холст, события страницы и хранилище вместо файлов.
//!
//! Время идёт, только пока вкладка на виду: в скрытой браузер кадров не рисует.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ratatui::Terminal;
use wasm_bindgen::prelude::*;
use web_sys::{
    AddEventListenerOptions, HtmlCanvasElement, KeyboardEvent, PointerEvent, Storage, WheelEvent, Window,
};

use crate::app::{App, Wish};
use crate::canvas::Canvas;
use crate::game::Game;
use crate::grid::cell_at;
use crate::input::{KeyCode, Mouse};
use crate::settings::Settings;
use crate::sound::Beeper;
use crate::{save, screen};

/// Все игры на этом адресе хранят данные вместе, поэтому имена свои.
const SAVE: &str = "asteroid-harvest:save";
const BROKEN: &str = "asteroid-harvest:broken-save";
const SETTINGS: &str = "asteroid-harvest:settings";
/// Какая вкладка играет.
const TAB: &str = "asteroid-harvest:tab";

/// Кадр, мс. Чаще незачем, как и в терминале.
const FRAME: f64 = 50.0;
const SAVE_EVERY: f64 = 60_000.0;
const LONGEST_STEP: f64 = 250.0;
/// Сколько ждать, пока прежняя вкладка запишет партию, мс.
const HAND_OVER: i32 = 250;
/// На сколько точек крутят колесо за один шаг списка.
const WHEEL_STEP: f64 = 40.0;

struct Page {
    app: App,
    terminal: Terminal<Canvas>,
    beeper: Beeper,
    settings: Settings,
    storage: Option<Storage>,
    start: f64,
    last: f64,
    saved: f64,
    /// Игру открыли в другой вкладке: здесь больше ничего не происходит.
    left: bool,
    /// Сколько накрутили колесом.
    wheel: f64,
    /// Где палец коснулся экрана и успел ли сдвинуться.
    touch: Option<(f64, f64, bool)>,
}

pub fn main() {
    std::panic::set_hook(Box::new(|info| {
        tell(&format!("Игра сломалась: {info}. Обновите страницу: последнее сохранение на месте."));
    }));
    let Some(window) = web_sys::window() else { return };
    // Прежняя вкладка увидит эту запись, сохранит партию и остановится.
    if let Some(storage) = storage(&window) {
        let _ = storage.set_item(TAB, &js_sys::Math::random().to_string());
    }
    let begin = Closure::once_into_js(begin);
    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(begin.unchecked_ref(), HAND_OVER);
}

fn storage(window: &Window) -> Option<Storage> {
    window.local_storage().ok().flatten()
}

fn new_game() -> Game {
    Game::new((js_sys::Date::now() as u64) << 10 | (js_sys::Math::random() * 1024.0) as u64)
}

/// Сообщение поверх холста.
fn tell(text: &str) {
    let Some(place) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("message"))
    else {
        return;
    };
    place.set_text_content(Some(text));
    let _ =
        if text.is_empty() { place.set_attribute("hidden", "") } else { place.remove_attribute("hidden") };
}

fn now() -> f64 {
    web_sys::window().and_then(|window| window.performance()).map_or(0.0, |clock| clock.now())
}

fn begin() {
    let Some(window) = web_sys::window() else { return };
    let canvas = window
        .document()
        .and_then(|document| document.get_element_by_id("screen"))
        .and_then(|found| found.dyn_into::<HtmlCanvasElement>().ok());
    let drawing = canvas.clone().and_then(Canvas::new);
    let (Some(canvas), Some(drawing)) = (canvas, drawing) else {
        return tell("Браузер не умеет рисовать на холсте. Попробуйте другой.");
    };
    let Ok(terminal) = Terminal::new(drawing);
    let storage = storage(&window);
    let read = |name| storage.as_ref().and_then(|storage| storage.get_item(name).ok().flatten());
    let mut app = match read(SAVE).map(|text| (save::decode(&text), text)) {
        None => App::new(new_game()),
        Some((Ok(game), _)) => App::resumed(game),
        Some((Err(why), text)) => {
            // Непонятное сохранение откладываем: вдруг это чья-то долгая жизнь.
            if let Some(storage) = &storage {
                let _ = storage.set_item(BROKEN, &text);
            }
            let mut app = App::new(new_game());
            app.say(format!("Начата новая партия: {why}"));
            app
        }
    };
    if storage.is_none() {
        app.say("Браузер не даёт сохранять. Закроете вкладку – партия пропадёт");
    }
    app.settings = read(SETTINGS).map_or_else(Settings::default, |text| Settings::decode(&text));
    let start = now();
    let page = Rc::new(RefCell::new(Page {
        settings: app.settings,
        app,
        terminal,
        beeper: Beeper::new(),
        storage,
        start,
        last: start,
        saved: start,
        left: false,
        wheel: 0.0,
        touch: None,
    }));
    tell("");
    listen(&window, &canvas, &page);
    animate(window, page);
}

/// Подписывает страницу на событие. Игра живёт, пока открыта вкладка, поэтому подписки не снимаются.
fn on<E: JsCast + 'static>(
    target: &web_sys::EventTarget,
    name: &str,
    page: &Rc<RefCell<Page>>,
    react: impl Fn(&mut Page, E) + 'static,
) {
    let page = page.clone();
    let listener = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
        // События не приходят одно внутри другого, но паника из-за этого была бы обиднее потерянного щелчка.
        if let Ok(mut page) = page.try_borrow_mut()
            && !page.left
        {
            react(&mut page, event.unchecked_into());
        }
    });
    let options = AddEventListenerOptions::new();
    options.set_passive(false);
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
        name,
        listener.as_ref().unchecked_ref(),
        &options,
    );
    listener.forget();
}

fn listen(window: &Window, canvas: &HtmlCanvasElement, page: &Rc<RefCell<Page>>) {
    on(window, "keydown", page, |page, event: KeyboardEvent| {
        // Сочетания – браузеру.
        if event.ctrl_key() || event.meta_key() || event.alt_key() {
            return;
        }
        if let Some(key) = key_of(&event.key(), event.shift_key()) {
            event.prevent_default();
            let wish = page.app.press(key);
            page.grant(wish);
        }
    });
    on(canvas, "pointerdown", page, |page, event: PointerEvent| {
        if event.pointer_type() == "mouse" {
            if event.button() == 0 {
                page.mouse(&event, Mouse::Click);
            }
        } else {
            page.touch = Some((event.offset_x().into(), event.offset_y().into(), false));
        }
    });
    on(canvas, "pointermove", page, |page, event: PointerEvent| {
        if event.pointer_type() == "mouse" {
            page.mouse(&event, Mouse::Move);
        } else {
            page.drag(event.offset_x().into(), event.offset_y().into());
        }
    });
    on(canvas, "pointerup", page, |page, event: PointerEvent| {
        if let Some((_, _, false)) = page.touch.take() {
            page.mouse(&event, Mouse::Click);
            // Палец убрали, и подсвечивать под ним нечего.
            page.app.pointer = None;
        }
    });
    on(canvas, "pointercancel", page, |page, _: PointerEvent| page.touch = None);
    on(canvas, "pointerleave", page, |page, _: PointerEvent| page.app.pointer = None);
    on(canvas, "contextmenu", page, |page, event: web_sys::MouseEvent| {
        event.prevent_default();
        let wish = page.app.point(Mouse::Back);
        page.grant(wish);
    });
    on(canvas, "wheel", page, |page, event: WheelEvent| {
        event.prevent_default();
        // Колесо мыши крутят щелчками, а тачпад – по точке.
        let line = if event.delta_mode() == WheelEvent::DOM_DELTA_PIXEL { 1.0 } else { WHEEL_STEP };
        page.wheel += event.delta_y() * line;
        let steps = (page.wheel / WHEEL_STEP).trunc();
        page.wheel -= steps * WHEEL_STEP;
        for _ in 0..steps.abs().min(5.0) as u32 {
            page.mouse(&event, |x, y| Mouse::Wheel { x, y, up: steps < 0.0 });
        }
    });
    on(window, "pagehide", page, |page, _: JsValue| page.save());
    if let Some(document) = window.document() {
        on(&document, "visibilitychange", page, |page, _: JsValue| page.save());
    }
    on(window, "storage", page, |page, event: web_sys::StorageEvent| {
        if event.key().as_deref() == Some(TAB) {
            page.save();
            page.left = true;
            tell("Игра открыта в другой вкладке. Чтобы вернуть её сюда, обновите страницу.");
        }
    });
}

/// То, что браузер вызывает перед каждым кадром.
type Frame = Closure<dyn FnMut()>;

fn animate(window: Window, page: Rc<RefCell<Page>>) {
    let next: Rc<RefCell<Option<Frame>>> = Rc::default();
    let again = next.clone();
    let view = window.clone();
    *next.borrow_mut() = Some(Closure::new(move || {
        let left = page.try_borrow_mut().is_ok_and(|mut page| {
            page.frame();
            page.left
        });
        if let Some(frame) = again.borrow().as_ref().filter(|_| !left) {
            let _ = view.request_animation_frame(frame.as_ref().unchecked_ref());
        }
    }));
    if let Some(frame) = next.borrow().as_ref() {
        let _ = window.request_animation_frame(frame.as_ref().unchecked_ref());
    }
}

impl Page {
    fn frame(&mut self) {
        if self.terminal.backend_mut().resize() {
            let _ = self.terminal.clear();
        }
        let now = now();
        if now - self.last < FRAME {
            return;
        }
        let was_over = self.app.over;
        let step = (now - self.last).min(LONGEST_STEP);
        self.app.advance(Duration::from_micros((step * 1000.0) as u64));
        self.last = now;
        if let Some(cue) = self.app.cue.take() {
            self.beeper.play(cue, Duration::from_micros(((now - self.start) * 1000.0) as u64));
        }
        self.app.settings.mute = self.beeper.is_mute();
        if self.app.settings != self.settings {
            self.settings = self.app.settings;
            self.write(SETTINGS, &self.settings.encode());
        }
        if self.app.over && !was_over {
            if let Some(storage) = &self.storage {
                let _ = storage.remove_item(SAVE);
            }
        } else if now - self.saved >= SAVE_EVERY {
            self.saved = now;
            self.save();
        }
        let _ = self.terminal.draw(|frame| screen::draw(frame, &self.app));
    }

    fn write(&self, name: &str, text: &str) -> bool {
        self.storage.as_ref().is_some_and(|storage| storage.set_item(name, text).is_ok())
    }

    fn save(&mut self) {
        // Погибшего сохранять незачем, его партия уже стёрта.
        if self.app.over || self.storage.is_none() {
            return;
        }
        let done = save::encode(&self.app.game).is_ok_and(|text| self.write(SAVE, &text));
        if !done {
            self.app.say("Сохранить не удалось: в браузере кончилось место");
        }
    }

    /// Закрыть вкладку сама игра не может, поэтому «выйти» – это сохранить и остановить время.
    fn grant(&mut self, wish: Wish) {
        match wish {
            Wish::Continue => {}
            Wish::NewGame => self.app.start_again(new_game()),
            Wish::Quit => {
                self.app.game.paused = true;
                self.save();
                self.app.say("Партия сохранена, вкладку можно закрыть. Пробел – продолжить");
            }
        }
    }

    fn mouse(&mut self, event: &web_sys::MouseEvent, what: impl Fn(u16, u16) -> Mouse) {
        let canvas = self.terminal.backend();
        let (x, y) = cell_at(&canvas.grid, canvas.density, event.offset_x().into(), event.offset_y().into());
        let wish = self.app.point(what(x, y));
        self.grant(wish);
    }

    /// Палец ведут по экрану: список под ним едет, как от колеса.
    fn drag(&mut self, x: f64, y: f64) {
        let canvas = self.terminal.backend();
        let (grid, density) = (canvas.grid, canvas.density);
        let row = f64::from(grid.cell.1) / density;
        let Some((_, from, moved)) = &mut self.touch else { return };
        let steps = ((y - *from) / row).trunc();
        if steps == 0.0 {
            return;
        }
        *from += steps * row;
        *moved = true;
        let (column, line) = cell_at(&grid, density, x, y);
        for _ in 0..steps.abs() as u32 {
            self.app.point(Mouse::Wheel { x: column, y: line, up: steps > 0.0 });
        }
    }
}

fn key_of(name: &str, shift: bool) -> Option<KeyCode> {
    let mut letters = name.chars();
    if let (Some(letter), None) = (letters.next(), letters.next()) {
        return Some(KeyCode::Char(letter));
    }
    Some(match name {
        "Enter" => KeyCode::Enter,
        "Escape" => KeyCode::Esc,
        "Tab" if shift => KeyCode::BackTab,
        "Tab" => KeyCode::Tab,
        "Backspace" => KeyCode::Backspace,
        "ArrowUp" => KeyCode::Up,
        "ArrowDown" => KeyCode::Down,
        "ArrowLeft" => KeyCode::Left,
        "ArrowRight" => KeyCode::Right,
        "Home" => KeyCode::Home,
        "End" => KeyCode::End,
        "PageUp" => KeyCode::PageUp,
        "PageDown" => KeyCode::PageDown,
        "F1" => KeyCode::F(1),
        _ => return None,
    })
}
