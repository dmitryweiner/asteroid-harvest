//! Окно телескопа: небо вокруг модуля. По горизонтали – направление, по вертикали – высота над плоскостью орбит.
//!
//! Небо рисуется по каталогу старателя, а не по настоящему миру: устаревшая запись стоит там, где камень ждут.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use world::{Body, DAY, Look, Place, Point, RockId, Time, View};

use crate::format;
use crate::menu;
use crate::planets::{self, Sight};

/// Поле зрения по ширине, градусы, от крупного увеличения к мелкому.
const FIELDS: [f64; 6] = [10.0, 20.0, 45.0, 90.0, 180.0, 360.0];
/// Выше и ниже этого телескоп не наклоняется.
const HIGHEST: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Direction {
    pub around: f64,
    pub above: f64,
}

/// Куда смотрит телескоп.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyEye {
    /// `None` – следит за целью наблюдения, а без неё смотрит на Цереру.
    center: Option<Direction>,
    zoom: usize,
}

impl Default for SkyEye {
    fn default() -> SkyEye {
        SkyEye { center: None, zoom: 3 }
    }
}

/// То, что видно на небе кроме звёзд.
#[derive(Clone, Debug)]
pub struct Thing {
    pub name: String,
    pub rock: Option<RockId>,
    /// Церера или планета.
    pub body: Option<Body>,
    /// До Солнца расстояние не пишем: оно не меняется.
    pub distance: Option<i64>,
    at: Direction,
    symbol: char,
    color: Color,
}

impl SkyEye {
    pub fn field(&self) -> f64 {
        FIELDS[self.zoom]
    }

    /// Увеличивает. То, что было в прицеле, встаёт в середину, чтобы не потеряться.
    pub fn closer(&mut self, view: &View) {
        if self.center.is_some()
            && let Some(thing) = self.aimed(view)
        {
            self.center = Some(thing.at);
        }
        self.zoom = self.zoom.saturating_sub(1);
    }

    pub fn farther(&mut self) {
        self.zoom = (self.zoom + 1).min(FIELDS.len() - 1);
    }

    /// Поворачивает на десятую часть поля зрения: столько же захватывает прицел, поэтому навестись можно на всё.
    pub fn shift(&mut self, view: &View, right: i32, up: i32) {
        let step = self.field() / 10.0;
        let from = self.center(view);
        self.center = Some(Direction {
            around: turn(from.around + step * right as f64),
            above: (from.above + step * up as f64).clamp(-HIGHEST, HIGHEST),
        });
    }

    /// Старатель повернул телескоп сам.
    pub fn is_turned(&self) -> bool {
        self.center.is_some()
    }

    pub fn reset(&mut self) {
        self.center = None;
    }

    pub fn center(&self, view: &View) -> Direction {
        if let Some(center) = self.center {
            return center;
        }
        let watched = match view.base.telescope.as_ref().map(|watch| (watch.look, watch.left)) {
            Some((Look::Visible(id) | Look::Spectrum(id), _)) => {
                view.rock(id).map(|rock| rock_direction(view, id, rock.place))
            }
            Some((Look::Thermal(id), _)) => view.ship(id).map(|ship| direction(view, ship.place, 0.0)),
            Some((Look::Body(body), _)) => planets::sight(view, body).map(|sight| body_direction(&sight)),
            // При обзоре неба телескоп обходит весь круг.
            Some((Look::Survey, left)) => {
                let done = 1.0 - left as f64 / world::balance::LOOK_SURVEY as f64;
                Some(Direction { around: turn(done * 360.0), above: 0.0 })
            }
            None => None,
        };
        watched.unwrap_or_else(|| direction(view, Point::CERES, 0.0))
    }

    /// То, что попало в прицел.
    pub fn aimed(&self, view: &View) -> Option<Thing> {
        let center = self.center(view);
        let away =
            |thing: &Thing| (turn(thing.at.around - center.around)).hypot(thing.at.above - center.above);
        let near = things(view).into_iter().filter(|thing| away(thing) <= self.field() / 10.0);
        near.min_by(|one, other| away(one).total_cmp(&away(other)))
    }
}

/// Угол от -180 до 180.
fn turn(angle: f64) -> f64 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

fn direction(view: &View, place: Point, above: f64) -> Direction {
    let here = view.module().place;
    let around = ((place.y - here.y) as f64).atan2((place.x - here.x) as f64).to_degrees();
    Direction { around, above }
}

/// Карта плоская, поэтому высоту над плоскостью орбит камню даёт его номер. Это упрощение только для вида.
fn rock_direction(view: &View, id: RockId, place: Point) -> Direction {
    let above = (scramble(id.0 as u64, 5) % 300) as f64 / 10.0 - 15.0;
    direction(view, place, above)
}

fn body_symbol(body: Body) -> (char, Color) {
    match body {
        Body::Ceres => ('C', Color::LightMagenta),
        Body::Mercury => ('●', Color::Gray),
        Body::Venus | Body::Saturn => ('●', Color::LightYellow),
        Body::Earth => ('●', Color::LightBlue),
        Body::Mars => ('●', Color::LightRed),
        Body::Jupiter => ('●', Color::White),
        Body::Uranus | Body::Neptune => ('●', Color::LightCyan),
    }
}

fn body_direction(sight: &Sight) -> Direction {
    Direction { around: sight.around, above: sight.above }
}

fn things(view: &View) -> Vec<Thing> {
    let here = view.module().place;
    let mut things = Vec::new();
    let mut add = |name: String, rock, distance, at, symbol, color| {
        things.push(Thing { name, rock, body: None, distance, at, symbol, color });
    };
    // Солнце на карте внизу и так далеко, что стоит на месте.
    add("Солнце".into(), None, None, Direction { around: -90.0, above: 0.0 }, 'O', Color::LightYellow);
    for one in &view.rocks {
        let distance = one.place.distance(here);
        let under_us = view.module().report.location == world::Location::At(Place::Rock(one.chart.rock));
        if !under_us && distance > 0 {
            let id = one.chart.rock;
            let at = rock_direction(view, id, one.place);
            add(format::rock(id), Some(id), Some(distance), at, menu::symbol(one), menu::rock_color(one));
        }
    }
    for ship in view.harvesters().filter(|ship| !ship.home) {
        let at = direction(view, ship.place, 0.0);
        add(ship.name.clone(), None, Some(ship.place.distance(here)), at, '<', Color::White);
    }
    let bodies = Body::ALL.into_iter().filter_map(|body| Some((body, planets::sight(view, body)?)));
    let mut all: Vec<Thing> = bodies
        .map(|(body, sight)| {
            let (symbol, color) = body_symbol(body);
            Thing {
                name: planets::name(body).into(),
                rock: None,
                body: Some(body),
                distance: Some(sight.distance),
                at: body_direction(&sight),
                symbol,
                color,
            }
        })
        .collect();
    // Планеты дальше всех, поэтому камни и корабли рисуются поверх них.
    all.append(&mut things);
    all
}

/// Кусок строки: её номер, первая и последняя клетка.
pub type Strip = (u16, u16, u16);

/// Рисует небо. `covered` – места, поверх которых потом ляжет текст: подписи объектов туда не попадут.
pub fn draw(buffer: &mut Buffer, area: Rect, eye: &SkyEye, view: &View, names: bool, covered: &[Strip]) {
    let center = eye.center(view);
    let column = eye.field() / area.width.max(1) as f64;
    // Клетка вдвое выше своей ширины.
    let cell = |at: Direction| {
        let x = (turn(at.around - center.around) / column).round() as i64 + area.width as i64 / 2;
        let y = area.height as i64 / 2 - ((at.above - center.above) / (2.0 * column)).round() as i64;
        let inside = (0..area.width as i64).contains(&x) && (0..area.height as i64).contains(&y);
        inside.then(|| (area.x + x as u16, area.y + y as u16))
    };
    let mut put = |at: Direction, symbol: char, color: Color| {
        if let Some(cell) = cell(at).and_then(|place| buffer.cell_mut(place)) {
            cell.set_char(symbol).set_fg(color);
        }
    };

    // Чем крупнее увеличение, тем более слабые звёзды видны: на экране их всегда примерно поровну.
    let cells = area.width as f64 * area.height as f64;
    let seen = eye.field() * column * 2.0 * area.height as f64 / (360.0 * 180.0);
    for number in 0..((cells * 0.06 / seen.min(1.0)) as u64).min(60_000) {
        let (symbol, color) = match scramble(number, 3) % 12 {
            0 | 1 => ('*', Color::Gray),
            2 => ('\'', Color::DarkGray),
            _ => ('.', Color::DarkGray),
        };
        put(star(number, view.time), symbol, color);
    }
    let things = things(view);
    for thing in &things {
        put(thing.at, thing.symbol, thing.color);
    }

    let aimed = eye.aimed(view).and_then(|thing| cell(thing.at));
    match aimed {
        Some((x, y)) => {
            for (x, bracket) in [(x.checked_sub(1), "["), (x.checked_add(1), "]")] {
                if let Some(x) = x.filter(|x| (area.left()..area.right()).contains(x)) {
                    buffer.set_string(x, y, bracket, Style::new().fg(Color::White));
                }
            }
        }
        None => {
            let (x, y) = (area.x + area.width / 2, area.y + area.height / 2);
            buffer.set_string(x, y, "+", Style::new().fg(Color::White));
        }
    }
    if !names {
        return;
    }
    // Подпись ставим, только если она не закроет другой объект или другую подпись. Прицел важнее всех.
    let mut cells: Vec<_> = things.iter().filter_map(|thing| Some((cell(thing.at)?, &thing.name))).collect();
    // Сам объект под текстом не виден, значит, и подписывать нечего.
    cells.retain(|((x, y), _)| !covered.iter().any(|(row, from, to)| row == y && (from..=to).contains(&x)));
    let mut taken: Vec<Strip> = cells.iter().map(|((x, y), _)| (*y, *x, *x)).collect();
    taken.extend(covered);
    let (first, rest): (Vec<_>, Vec<_>) = cells.iter().partition(|(place, _)| Some(*place) == aimed);
    for ((x, y), name) in first.into_iter().chain(rest) {
        let start = if Some((x, y)) == aimed { x + 3 } else { x + 2 };
        let end = start + name.chars().count() as u16;
        let free = taken.iter().all(|(row, from, to)| *row != y || end < *from || start > *to + 1);
        if free && end <= area.right() {
            // Вокруг подписи по пустой клетке, иначе звезда рядом сойдёт за точку в имени.
            let label = if end < area.right() { format!(" {name} ") } else { format!(" {name}") };
            buffer.set_string(start - 1, y, label, Style::new().fg(Color::DarkGray));
            taken.push((y, start, end - 1));
        }
    }
}

/// Звезда номер `number`. Модуль вместе с Церерой обходит Солнце за 4,6 года, и небо поворачивается вокруг него.
fn star(number: u64, time: Time) -> Direction {
    let year = 4.6 * 365.25 * DAY as f64;
    let fraction = |salt| (scramble(number, salt) % 1_000_000) as f64 / 1_000_000.0;
    Direction {
        around: turn(fraction(1) * 360.0 + time as f64 / year * 360.0),
        above: fraction(2) * 180.0 - 90.0,
    }
}

/// Случайное с виду, но всегда одинаковое число.
pub fn scramble(x: u64, y: u64) -> u64 {
    let mut value = x.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ y.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    value ^= value >> 29;
    value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^ (value >> 32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn telescope_looks_at_ceres_until_it_is_turned() {
        let view = Game::new(812).view();
        let mut eye = SkyEye::default();
        assert_eq!(eye.aimed(&view).unwrap().name, "Церера");
        eye.shift(&view, 3, 3);
        assert_ne!(eye.center(&view), SkyEye::default().center(&view));
        eye.reset();
        assert_eq!(eye.aimed(&view).unwrap().name, "Церера");
    }

    #[test]
    fn zooming_in_keeps_the_target() {
        let view = Game::new(812).view();
        let ceres = SkyEye::default().center(&view);
        let aside = Direction { around: ceres.around + 5.0, above: -4.0 };
        let mut eye = SkyEye { center: Some(aside), zoom: 3 };
        let target = eye.aimed(&view).unwrap().name;
        for _ in 0..5 {
            eye.closer(&view);
            assert_eq!(eye.aimed(&view).unwrap().name, target);
        }
    }

    #[test]
    fn full_circle_comes_back() {
        let view = Game::new(812).view();
        let mut eye = SkyEye::default();
        eye.shift(&view, 1, 0);
        let start = eye.center(&view);
        for _ in 0..40 {
            eye.shift(&view, 1, 0);
        }
        assert!(turn(eye.center(&view).around - start.around).abs() < 1e-6, "40 шагов по 9° – полный круг");
        for _ in 0..100 {
            eye.shift(&view, 0, 1);
        }
        assert_eq!(eye.center(&view).above, HIGHEST);
    }

    #[test]
    fn every_catalogued_rock_can_be_aimed_at() {
        let view = Game::new(812).view();
        for one in view.rocks.iter().filter(|rock| rock.place != view.module().place) {
            let id = one.chart.rock;
            let at = rock_direction(&view, id, one.place);
            let eye = SkyEye { center: Some(at), zoom: 0 };
            // На самом крупном увеличении в прицеле либо этот камень, либо ближайший к нему по небу.
            assert!(eye.aimed(&view).is_some(), "{id:?}");
        }
    }

    #[test]
    fn stars_drift_a_fifth_of_a_degree_a_day() {
        let moved = turn(star(7, DAY).around - star(7, 0).around);
        assert!((moved - 0.214).abs() < 0.01, "{moved}");
    }
}
