//! Окно радара: что летает совсем рядом с модулем.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use world::balance::RADAR_RANGE;
use world::{Echo, EchoKind, Time, View};

use crate::format::{self, distance};
use crate::menu;
use crate::sky::scramble;

/// Радиус круга, м.
const RANGES: [i64; 5] = [50_000, 200_000, 1_000_000, 5_000_000, RADAR_RANGE];
/// Дальше этого пылинку не разглядеть, м.
const DUST_RANGE: i64 = 500_000;
/// Луч обходит круг за столько настоящих секунд.
const SWEEP: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RadarEye {
    pub open: bool,
    zoom: usize,
}

impl Default for RadarEye {
    fn default() -> RadarEye {
        RadarEye { open: false, zoom: 1 }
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
}

/// `clock` – настоящее время с начала игры без пауз, по нему движется луч.
pub fn draw(frame: &mut Frame, area: Rect, eye: &RadarEye, view: &View, clock: Duration) {
    let [scope, list] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(32)]).areas(area);
    let dust: Vec<(f64, f64)> =
        dust(view.time).into_iter().filter(|(x, y)| x.hypot(*y) <= DUST_RANGE as f64).collect();
    draw_scope(frame, scope, eye, view, clock, &dust);
    draw_list(frame, list, view, dust.len());
}

fn draw_scope(
    frame: &mut Frame,
    area: Rect,
    eye: &RadarEye,
    view: &View,
    clock: Duration,
    dust: &[(f64, f64)],
) {
    let buffer = frame.buffer_mut();
    let rows = (area.height as f64 / 2.0).min(area.width as f64 / 4.0) - 0.5;
    let (middle_x, middle_y) = (area.width as i64 / 2, area.height as i64 / 2);
    let beam = (clock.as_secs_f64() / SWEEP).fract() * 360.0;
    for y in 0..area.height {
        for x in 0..area.width {
            // Клетка вдвое выше своей ширины.
            let (right, up) = ((x as i64 - middle_x) as f64 / 2.0, (middle_y - y as i64) as f64);
            let away = right.hypot(up);
            // Угол по часовой стрелке от верха, как у настоящего радара.
            let behind = (beam - right.atan2(up).to_degrees()).rem_euclid(360.0);
            let ring = (away - rows).abs() < 0.5 || (away - rows / 2.0).abs() < 0.3;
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
    let row = eye.range() as f64 / rows;
    let mut put = |x: f64, y: f64, symbol: char, color: Color| {
        if x.hypot(y) > eye.range() as f64 {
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
                EchoKind::Neighbour => ('>', Color::LightGreen),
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
        EchoKind::Neighbour => "Сосед".into(),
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
