//! Окно радара: что летает совсем рядом с модулем.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use world::balance::RADAR_RANGE;
use world::{Echo, EchoKind, RaidPhase, Time, View};

use crate::format::{self, distance};
use crate::menu;
use crate::sky::scramble;

/// Радиус круга, м.
const RANGES: [i64; 5] = [50_000, 200_000, 1_000_000, 5_000_000, RADAR_RANGE];
/// Дальше этого пылинку не разглядеть, м.
const DUST_RANGE: i64 = 500_000;
/// За столько настоящих секунд луч обходит круг на каждой дальности. Эхо издалека возвращается дольше
/// (с 20 тыс. км – 0,13 с), поэтому чем дальше смотрит радар, тем медленнее луч.
const SWEEPS: [f64; 5] = [2.0, 3.0, 4.0, 6.0, 9.0];
/// Масштаб меняется плавно: за столько секунд проходит бо́льшая часть пути.
const ZOOM_TIME: f64 = 0.12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadarEye {
    pub open: bool,
    zoom: usize,
    /// Радиус круга, который нарисован сейчас, м. Догоняет выбранный.
    shown: f64,
    /// Куда смотрит луч, градусы по часовой стрелке от верха.
    beam: f64,
}

impl Default for RadarEye {
    fn default() -> RadarEye {
        RadarEye { open: false, zoom: 1, shown: RANGES[1] as f64, beam: 0.0 }
    }
}

impl RadarEye {
    pub fn range(&self) -> i64 {
        RANGES[self.zoom]
    }

    pub fn closer(&mut self) {
        self.zoom = self.zoom.saturating_sub(1);
    }

    pub fn farther(&mut self) {
        self.zoom = (self.zoom + 1).min(RANGES.len() - 1);
    }

    /// Прошло настоящее время. На паузе луч стоит, а масштаб меняется всё равно.
    pub fn advance(&mut self, real: Duration, paused: bool) {
        let seconds = real.as_secs_f64();
        if !paused {
            self.beam = (self.beam + seconds / SWEEPS[self.zoom] * 360.0) % 360.0;
        }
        // Расстояния отличаются в разы, поэтому ровным выглядит движение по логарифму.
        let left = (self.range() as f64 / self.shown).ln() * (-seconds / ZOOM_TIME).exp();
        self.shown = if left.abs() < 0.01 { self.range() as f64 } else { self.range() as f64 / left.exp() };
    }

    /// Кольца на круглых расстояниях, м: 1, 2, 5, 10, 20, 50 км и так далее, сколько помещается в круг.
    fn rings(&self) -> Vec<f64> {
        let ladder = (3..=7).flat_map(|power| [1.0, 2.0, 5.0].map(|step| step * 10f64.powi(power)));
        // Мельче седьмой части круга кольцо сливается с модулем.
        ladder.filter(|ring| *ring > self.shown / 7.0 && *ring < self.shown * 0.97).collect()
    }
}

pub fn draw(frame: &mut Frame, area: Rect, eye: &RadarEye, view: &View) {
    let [scope, list] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(32)]).areas(area);
    let dust: Vec<(f64, f64)> =
        dust(view.time).into_iter().filter(|(x, y)| x.hypot(*y) <= DUST_RANGE as f64).collect();
    draw_scope(frame, scope, eye, view, &dust);
    draw_list(frame, list, view, dust.len());
}

fn draw_scope(frame: &mut Frame, area: Rect, eye: &RadarEye, view: &View, dust: &[(f64, f64)]) {
    let buffer = frame.buffer_mut();
    let rows = (area.height as f64 / 2.0).min(area.width as f64 / 4.0) - 0.5;
    let (middle_x, middle_y) = (area.width as i64 / 2, area.height as i64 / 2);
    let row = eye.shown / rows;
    let rings: Vec<f64> = eye.rings().into_iter().map(|ring| ring / row).collect();
    for y in 0..area.height {
        for x in 0..area.width {
            // Клетка вдвое выше своей ширины.
            let (right, up) = ((x as i64 - middle_x) as f64 / 2.0, (middle_y - y as i64) as f64);
            let away = right.hypot(up);
            // Угол по часовой стрелке от верха, как у настоящего радара.
            let behind = (eye.beam - right.atan2(up).to_degrees()).rem_euclid(360.0);
            let ring = (away - rows).abs() < 0.5 || rings.iter().any(|ring| (away - ring).abs() < 0.3);
            let (symbol, color) = match () {
                _ if ring => ('·', Color::DarkGray),
                _ if view.module().report.battery == 0 || away > rows => continue,
                _ if behind < 8.0 => ('░', Color::Green),
                _ if behind < 45.0 && (x + y) % 3 == 0 => ('·', Color::Green),
                _ => continue,
            };
            if let Some(cell) = buffer.cell_mut((area.x + x, area.y + y)) {
                cell.set_char(symbol).set_fg(color);
            }
        }
    }
    // Подписи колец – справа от верхней половины вертикали.
    for ring in eye.rings() {
        let line = middle_y - (ring / row).round() as i64;
        if line >= 0 {
            let place = (area.x + middle_x as u16 + 1, area.y + line as u16);
            buffer.set_stringn(place.0, place.1, distance(ring as i64), 10, Color::DarkGray);
        }
    }
    let mut put = |x: f64, y: f64, symbol: char, color: Color| {
        if x.hypot(y) > eye.shown {
            return;
        }
        let column = middle_x + (x / row * 2.0).round() as i64;
        let line = middle_y - (y / row).round() as i64;
        if (0..area.width as i64).contains(&column)
            && (0..area.height as i64).contains(&line)
            && let Some(cell) = buffer.cell_mut((area.x + column as u16, area.y + line as u16))
        {
            cell.set_char(symbol).set_fg(color);
        }
    };
    if view.module().report.battery > 0 {
        for (x, y) in dust {
            put(*x, *y, '.', Color::Gray);
        }
        let here = view.module().place;
        for echo in &view.radar {
            let (symbol, color) = match echo.what {
                EchoKind::Rock(id) => view
                    .rock(id)
                    .map_or(('?', Color::Yellow), |rock| (menu::symbol(rock), menu::rock_color(rock))),
                EchoKind::Ship(_) => ('<', Color::White),
                EchoKind::Guest(who) => ('‹', menu::guest_color(view, who)),
                EchoKind::Neighbour => ('>', Color::LightGreen),
                EchoKind::Stranger => ('!', Color::LightRed),
            };
            put((echo.place.x - here.x) as f64, (echo.place.y - here.y) as f64, symbol, color);
        }
    }
    put(0.0, 0.0, '@', Color::White);
}

fn draw_list(frame: &mut Frame, area: Rect, view: &View, dust: usize) {
    let mut lines = Vec::new();
    if view.module().report.battery == 0 {
        lines.push(Line::from("Нет тока, радар выключен".fg(Color::Yellow)));
    } else {
        let here = view.module().place;
        for echo in &view.radar {
            let away = echo.place.distance(here);
            let place = if away < 1000 { "рядом".into() } else { distance(away) };
            lines.push(Line::from(format!("{}: {place}", name(view, echo))));
        }
        lines.push(Line::default());
        lines.push(Line::from(match dust {
            0 => "Пыли нет".into(),
            count => format!("Пылинок: {count}, летят мимо"),
        }));
        // Корабль у того же камня – не гость.
        if view.radar.iter().all(|echo| echo.place.distance(here) < 1000) {
            lines.push(Line::from("Больше никого. Очень далеко никого"));
        }
        lines.push(Line::default());
        lines.push(Line::from(format!("Дальше {} не видит", distance(RADAR_RANGE)).fg(Color::DarkGray)));
    }
    frame.render_widget(Paragraph::new(lines).fg(Color::Gray).wrap(Wrap { trim: true }), area);
}

fn name(view: &View, echo: &Echo) -> String {
    match echo.what {
        EchoKind::Rock(id) if view.rock(id).is_some() => format::rock(id),
        EchoKind::Rock(_) => "Незнакомый камень".into(),
        EchoKind::Ship(id) => {
            view.ship(id).map_or("Чужой корабль".into(), |ship| format::ship(ship).into())
        }
        EchoKind::Guest(who) => format!("{}, комбайн", menu::guest_name(view, who)),
        EchoKind::Neighbour => "Сосед".into(),
        // Метеориты не тормозят: с этой минуты ясно, кто это.
        EchoKind::Stranger if view.raid.as_ref().is_some_and(|raid| raid.phase != RaidPhase::Coasting) => {
            "Пираты".into()
        }
        EchoKind::Stranger => "Без позывных".into(),
    }
}

/// Пылинки, которые пролетают мимо. Они только для вида: на мир не влияют и всегда промахиваются.
fn dust(time: Time) -> Vec<(f64, f64)> {
    /// Столько секунд пылинка на экране: летит она 5 км/с, это обычная скорость встречи в Поясе.
    const LIFE: i64 = 400;
    const SPEED: f64 = 5_000.0;
    (0..6)
        .map(|slot| {
            let shifted = time + slot * 67;
            let seed = scramble((shifted / LIFE) as u64, slot as u64);
            let angle = (seed % 360) as f64;
            // Ближе 20 км не подходит.
            let miss = 20_000.0 + (seed / 360 % 400) as f64 * 1000.0;
            let along = ((shifted % LIFE) - LIFE / 2) as f64 * SPEED;
            let (sin, cos) = angle.to_radians().sin_cos();
            (along * cos - miss * sin, along * sin + miss * cos)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_stand_on_round_distances_of_every_range() {
        let mut eye = RadarEye::default();
        for _ in RANGES {
            eye.closer();
        }
        let mut seen = Vec::new();
        for _ in RANGES {
            eye.advance(Duration::from_secs(5), true);
            assert_eq!(eye.shown, eye.range() as f64);
            let rings: Vec<i64> = eye.rings().into_iter().map(|ring| ring as i64 / 1000).collect();
            assert!((2..=3).contains(&rings.len()), "{rings:?}");
            assert!(!seen.contains(&rings), "у каждой дальности свои кольца: {rings:?}");
            seen.push(rings);
            eye.farther();
        }
        assert_eq!(seen[0], [10, 20]);
        assert_eq!(seen[4], [5_000, 10_000]);
    }

    #[test]
    fn range_changes_smoothly_even_on_pause_and_the_beam_slows_down() {
        let mut eye = RadarEye::default();
        eye.farther();
        let mut before = eye.shown;
        for _ in 0..5 {
            eye.advance(Duration::from_millis(50), true);
            assert!(eye.shown > before && eye.shown < eye.range() as f64);
            before = eye.shown;
        }
        assert_eq!(eye.beam, 0.0, "на паузе луч стоит");
        let turn = |mut eye: RadarEye| {
            eye.advance(Duration::from_millis(50), false);
            eye.beam
        };
        let near = turn(eye);
        eye.farther();
        assert!(turn(eye) < near);
    }

    #[test]
    fn dust_flies_smoothly_and_always_misses() {
        let mut seen = 0;
        for time in 0..5_000 {
            for (now, next) in dust(time).into_iter().zip(dust(time + 1)) {
                assert!(now.0.hypot(now.1) >= 19_999.0);
                let step = (next.0 - now.0).hypot(next.1 - now.1);
                // Либо летит дальше, либо на её место пришла другая.
                seen += i32::from((step - 5_000.0).abs() < 1.0);
            }
        }
        assert!(seen > 29_000, "{seen}");
    }
}
