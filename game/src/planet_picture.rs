//! Снимок Цереры или планеты: шар, освещённый с той стороны, где Солнце, и то, что на нём видно.
//!
//! Размер диска, фаза и раскрытие колец настоящие. Вращение ускорено, а спутники пододвинуты, чтобы поместились в кадр.

use std::f64::consts::{PI, TAU};
use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use world::{Body, View};

use crate::format::{distance, duration};
use crate::planets::{self, Sight};
use crate::sky::scramble;

/// Планета поворачивается целиком за столько настоящих секунд.
const TURN: f64 = 24.0;
/// Темнее этого – ночная сторона.
const NIGHT: f64 = 0.03;
/// Если деталей поперёк диска меньше, диск рисуется меньше.
const SHARP: f64 = 40.0;
/// Луна: где стоит и радиус, в радиусах Земли.
const MOON: (f64, f64, f64) = (1.12, 0.92, 0.27);
/// Кольца Сатурна в его радиусах: начало и конец каждого, знак и цвет. Между двумя последними – щель Кассини.
const RINGS: [(f64, f64, char, Color); 3] =
    [(1.24, 1.53, '░', Color::Gray), (1.53, 1.95, '▓', Color::White), (2.03, 2.27, '▒', Color::Gray)];

/// Суша по клеткам 5×5°, сверху север, слева 180° западной долготы. Из Natural Earth, это общественное достояние.
const LAND: [&str; 36] = [
    "........................................................................",
    "...................###....#####.........................................",
    ".................####.##########........................#...............",
    "...........####.#.###....#######....................##########..#.......",
    "#..#################.##..#####.........#####.###########################",
    "...###############...##...##.........##################################.",
    ".........#########..####.............##..#######################...##...",
    "..........###############..........#.###########################........",
    "...........############............#############################........",
    "...........###########............###.####..##################..........",
    "...........##########.............##.#....##################.#..........",
    "............########..............#####.#..#################............",
    ".............####................###########################............",
    "...............##................###############..#########.............",
    "................###..............##############....##..###..............",
    "..................#..............#############.....#....##..............",
    "....................####..........############..........................",
    "....................######............#######...........#.##............",
    "....................#######...........######............#.#....#........",
    "....................#########.........######....................#.......",
    ".....................#######...........#####..................#.........",
    "......................######..........######.#..............#####.......",
    "......................######...........####..#.............#######......",
    "......................####.............####................########.....",
    "......................####..............##.................##..###......",
    ".....................###........................................##......",
    ".....................##.................................................",
    ".....................##.................................................",
    ".....................#..................................................",
    "........................................................................",
    "........................................................................",
    ".............................................###....#############.......",
    ".....................###.........#####################################..",
    "......###############.........#######################################...",
    ".....###################.############################################...",
    "########################################################################",
];

type Vector = [f64; 3];

/// Плавный шум от 0 до 1: из него облака, кратеры и пятна.
fn noise(place: Vector, scale: f64, salt: u64) -> f64 {
    let place = place.map(|side| (side + 2.0) * scale);
    let (floor, part) = (place.map(f64::floor), place.map(|side| side - side.floor()));
    let smooth = part.map(|side| side * side * (3.0 - 2.0 * side));
    (0..8_u64)
        .map(|corner| {
            let far = [corner & 1, corner >> 1 & 1, corner >> 2];
            let weight: f64 =
                (0..3).map(|axis| if far[axis] == 1 { smooth[axis] } else { 1.0 - smooth[axis] }).product();
            let [x, y, z] = [0, 1, 2].map(|axis| floor[axis] as u64 + far[axis]);
            weight * (scramble(x + y * 1000 + z * 1_000_000, 90 + salt) % 1000) as f64 / 1000.0
        })
        .sum()
}

/// Цвет поверхности. Широта и долгота в градусах, долгота от -180 до 180.
fn surface(body: Body, lat: f64, lon: f64) -> Color {
    let (up, round) = (lat.to_radians(), lon.to_radians());
    let place = [up.cos() * round.sin(), up.sin(), up.cos() * round.cos()];
    let spot = |at: f64, along: f64, size: f64| (lat - at).hypot((lon - along) * up.cos()) < size;
    let grey = |salt| match noise(place, 4.0, salt) {
        dark if dark < 0.42 => Color::DarkGray,
        light if light > 0.72 => Color::White,
        _ => Color::Gray,
    };
    match body {
        // Белые пятна кратера Оккатор.
        Body::Ceres if spot(19.8, -120.7, 9.0) || spot(20.0, -105.0, 5.0) => Color::LightYellow,
        Body::Ceres => grey(1),
        Body::Mercury => grey(2),
        Body::Venus => {
            if noise([place[0] * 0.6, place[1] * 2.0, place[2] * 0.6], 2.0, 3) > 0.55 {
                Color::White
            } else {
                Color::LightYellow
            }
        }
        Body::Earth => {
            let row = ((90.0 - lat) / 5.0).clamp(0.0, 35.0) as usize;
            let column = ((lon + 180.0) / 5.0).clamp(0.0, 71.0) as usize;
            let land = LAND[row].as_bytes()[column] == b'#';
            let desert = (15.0..32.0).contains(&lat) && (-17.0..60.0).contains(&lon)
                || (-30.0..-20.0).contains(&lat) && (115.0..143.0).contains(&lon);
            if lat > 80.0 || lat < -65.0 || noise(place, 3.0, 4) > 0.70 {
                Color::White
            } else if land && desert {
                Color::Yellow
            } else if land {
                Color::Green
            } else {
                Color::Blue
            }
        }
        Body::Mars if lat > 78.0 || lat < -83.0 => Color::White,
        Body::Mars if noise(place, 2.5, 5) > 0.58 => Color::Red,
        Body::Mars => Color::LightRed,
        // Большое красное пятно.
        Body::Jupiter if spot(-22.0, 0.0, 11.0) => Color::LightRed,
        Body::Jupiter => match (lat + 4.0 * noise(place, 3.0, 6)).abs() {
            belt if (8.0..20.0).contains(&belt) || (28.0..34.0).contains(&belt) => Color::Yellow,
            pole if pole > 55.0 => Color::Gray,
            _ => Color::White,
        },
        Body::Saturn => match lat.abs() {
            belt if (12.0..24.0).contains(&belt) || (40.0..50.0).contains(&belt) => Color::Yellow,
            _ => Color::LightYellow,
        },
        Body::Uranus => Color::LightCyan,
        Body::Neptune if noise([place[0], place[1] * 3.0, place[2]], 2.0, 7) > 0.68 => Color::LightCyan,
        Body::Neptune => Color::LightBlue,
    }
}

/// Наклон оси к картинной плоскости, градусы: только для вида.
fn tilt(body: Body) -> f64 {
    match body {
        Body::Earth => 23.4,
        Body::Mars => 25.2,
        Body::Neptune => 28.0,
        _ => 0.0,
    }
}

/// Огни базы на ночной стороне Цереры.
const LIGHTS: [(f64, f64); 4] = [(6.0, 40.0), (2.0, 52.0), (-4.0, 44.0), (28.0, -60.0)];

/// Точка шара радиусом 1: освещённость, широта и долгота. `None` – мимо.
fn on_ball(x: f64, y: f64, sun: Vector, tilt: f64, spin: f64) -> Option<(f64, f64, f64)> {
    let flat = x * x + y * y;
    if flat >= 1.0 {
        return None;
    }
    let z = (1.0 - flat).sqrt();
    let light = x * sun[0] + z * sun[2];
    let (sin, cos) = tilt.to_radians().sin_cos();
    // Север наклонён вправо.
    let (across, up) = (x * cos - y * sin, x * sin + y * cos);
    let lon = (across.atan2(z) - spin + PI).rem_euclid(TAU) - PI;
    Some((light, up.clamp(-1.0, 1.0).asin().to_degrees(), lon.to_degrees()))
}

/// Снимок в координатах, где радиус планеты – единица.
struct Picture {
    body: Body,
    sun: Vector,
    spin: f64,
    rings: f64,
}

impl Picture {
    fn new(body: Body, sight: &Sight, clock: Duration) -> Picture {
        let (sin, cos) = sight.phase.to_radians().sin_cos();
        let side = if sight.sun_on_right() { sin } else { -sin };
        // Ребром кольца не толще волоса, но делить на ноль нельзя.
        let rings = if sight.rings.abs() < 0.02 { 0.02 } else { sight.rings };
        Picture { body, sun: [side, 0.0, cos], spin: clock.as_secs_f64() / TURN * TAU, rings }
    }

    /// Насколько далеко от середины есть что рисовать: вправо и вверх.
    fn reach(&self) -> (f64, f64) {
        match self.body {
            Body::Saturn => (2.35, 1.1),
            Body::Jupiter => (2.2, 1.1),
            Body::Earth => (1.42, 1.22),
            _ => (1.1, 1.1),
        }
    }

    fn ring(&self, x: f64, y: f64) -> Option<(char, Color)> {
        if self.body != Body::Saturn {
            return None;
        }
        let away = x.hypot(y / self.rings);
        RINGS
            .iter()
            .find(|(from, to, ..)| (*from..*to).contains(&away))
            .map(|(.., symbol, color)| (*symbol, *color))
    }

    fn look(&self, x: f64, y: f64) -> Option<(char, Color)> {
        let ring = self.ring(x, y);
        // Ближняя половина колец ниже середины, если мы смотрим с севера.
        if ring.is_some() && y * self.rings < 0.0 {
            return ring;
        }
        if let Some((light, lat, lon)) = on_ball(x, y, self.sun, tilt(self.body), self.spin) {
            return Some(self.shade(light, lat, lon));
        }
        if self.body == Body::Earth {
            let (right, up, size) = MOON;
            let ball = on_ball((x - right) / size, (y - up) / size, self.sun, 0.0, 0.0);
            return ball.map(|(light, ..)| shaded(light, Color::Gray));
        }
        ring
    }

    fn shade(&self, light: f64, lat: f64, lon: f64) -> (char, Color) {
        let lamp = |(at, along): &(f64, f64)| (lat - at).abs() < 4.0 && (lon - along).abs() < 4.0;
        if light < NIGHT && self.body == Body::Ceres && LIGHTS.iter().any(lamp) {
            return ('*', Color::LightYellow);
        }
        shaded(light, surface(self.body, lat, lon))
    }

    /// Четыре больших спутника Юпитера: порядок и периоды настоящие, расстояния сжаты.
    fn moons(&self) -> Vec<f64> {
        if self.body != Body::Jupiter {
            return Vec::new();
        }
        let around = [(1.3, 1.77), (1.55, 3.55), (1.8, 7.15), (2.1, 16.69)].into_iter().enumerate();
        let places =
            around.map(|(number, (far, days))| far * (self.spin * 0.41 / days + number as f64 * 2.0).cos());
        // Перед диском и за ним их не видно.
        places.filter(|place| place.abs() > 1.05).collect()
    }
}

fn shaded(light: f64, color: Color) -> (char, Color) {
    match light {
        _ if light < NIGHT => ('░', Color::DarkGray),
        _ if light < 0.30 => ('▒', color),
        _ if light < 0.65 => ('▓', color),
        _ => ('█', color),
    }
}

/// `clock` – настоящее время без пауз, по нему планета вращается.
pub fn draw(frame: &mut Frame, area: Rect, view: &View, body: Body, clock: Duration) {
    let [picture, text] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(34)]).spacing(1).areas(area);
    let sight = planets::sight(view, body);
    if let Some(sight) = &sight {
        draw_ball(frame, picture, body, sight, clock);
    }
    let lines = facts(view, body, sight.as_ref());
    frame.render_widget(Paragraph::new(lines).fg(Color::Gray).wrap(Wrap { trim: true }), text);
}

fn draw_ball(frame: &mut Frame, area: Rect, body: Body, sight: &Sight, clock: Duration) {
    let picture = Picture::new(body, sight, clock);
    let (right, up) = picture.reach();
    // Далёкая планета меньше: придумывать подробности, которых не видно, незачем.
    let small = (sight.details(body) / SHARP).clamp(0.3, 1.0);
    // Клетка вдвое выше своей ширины.
    let row = (2.0 * up / area.height.max(1) as f64).max(4.0 * right / area.width.max(1) as f64) / small;
    let buffer = frame.buffer_mut();
    let mut put = |x: u16, y: u16, (symbol, color): (char, Color)| {
        if let Some(cell) = buffer.cell_mut((area.x + x, area.y + y)) {
            cell.set_char(symbol).set_fg(color);
        }
    };
    for y in 0..area.height {
        for x in 0..area.width {
            let across = (x as f64 + 0.5 - area.width as f64 / 2.0) * row / 2.0;
            let height = (area.height as f64 / 2.0 - y as f64 - 0.5) * row;
            if let Some(look) = picture.look(across, height) {
                put(x, y, look);
            }
        }
    }
    for moon in picture.moons() {
        let x = moon / row * 2.0 + area.width as f64 / 2.0;
        if (0.0..area.width as f64).contains(&x) {
            put(x as u16, area.height / 2, ('•', Color::White));
        }
    }
}

fn facts(view: &View, body: Body, sight: Option<&Sight>) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(planets::name(body).fg(Color::White))];
    let Some(sight) = sight else {
        lines.push(Line::from("Вы на ней стоите. Телескоп не нужен, выйдите наружу"));
        return lines;
    };
    lines.push(Line::from(format!("До {} {}", whom(body), distance(sight.distance))));
    let light = sight.light_time();
    if light >= 60 {
        lines.push(Line::from(format!("Свет оттуда идёт {}", duration(light))));
    }
    lines.push(Line::from(format!("Освещено {}% диска", sight.lit())));
    lines.push(Line::from(format!("Один оборот – {}", planets::day_length(body))));
    lines.push(Line::default());
    lines.push(Line::from(planets::remark(body, view.time)));
    let moved = match body {
        Body::Earth => Some("Луна пододвинута: на самом деле до неё тридцать таких планет"),
        Body::Jupiter => Some("Спутники пододвинуты, иначе не поместились бы"),
        _ => None,
    };
    if let Some(moved) = moved {
        lines.push(Line::default());
        lines.push(Line::from(moved.fg(Color::DarkGray)));
    }
    lines
}

fn whom(body: Body) -> &'static str {
    if matches!(body, Body::Ceres | Body::Venus | Body::Earth) { "неё" } else { "него" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use std::collections::BTreeSet;

    fn picture(body: Body, phase: f64) -> Picture {
        let mut sight = planets::sight(&Game::new(812).view(), body).unwrap();
        (sight.phase, sight.rings) = (phase, 0.4);
        Picture::new(body, &sight, Duration::ZERO)
    }

    fn colors(picture: &Picture) -> BTreeSet<String> {
        let points = (-20..=20).flat_map(|y| (-20..=20).map(move |x| (x as f64 / 20.0, y as f64 / 20.0)));
        points.filter_map(|(x, y)| picture.look(x, y)).map(|(_, color)| color.to_string()).collect()
    }

    #[test]
    fn earth_has_seas_land_and_clouds() {
        let mut seen = BTreeSet::new();
        for hour in 0..24 {
            seen.extend(colors(&Picture { spin: hour as f64 / 24.0 * TAU, ..picture(Body::Earth, 0.0) }));
        }
        for color in ["Blue", "Green", "White", "Yellow"] {
            assert!(seen.contains(color), "нет {color}: {seen:?}");
        }
        assert!(LAND.iter().all(|row| row.len() == 72));
        // Африка на месте, а посреди Тихого океана суши нет.
        let land = |lat: f64, lon: f64| {
            LAND[((90.0 - lat) / 5.0) as usize].as_bytes()[((lon + 180.0) / 5.0) as usize]
        };
        assert_eq!((land(5.0, 22.0), land(0.0, -150.0)), (b'#', b'.'));
    }

    #[test]
    fn crescent_is_on_the_sunny_side() {
        let thin = picture(Body::Venus, 140.0);
        let day = |x: f64| thin.look(x, 0.0).unwrap().1 != Color::DarkGray;
        assert_eq!(day(0.97), thin.sun[0] > 0.0);
        assert_eq!(day(-0.97), thin.sun[0] < 0.0);
        assert!(!day(0.0));
    }

    #[test]
    fn rings_go_around_saturn() {
        let saturn = picture(Body::Saturn, 0.0);
        assert!(saturn.look(1.7, 0.0).is_some() && saturn.look(1.99, 0.0).is_none(), "щель Кассини");
        assert!(
            saturn.look(0.0, -0.6).unwrap().1 != saturn.look(0.0, 0.6).unwrap().1,
            "спереди кольцо, сзади шар"
        );
        assert!(picture(Body::Neptune, 0.0).look(1.7, 0.0).is_none());
    }

    #[test]
    fn lights_burn_on_the_night_side_of_ceres() {
        let lamps = |phase| {
            let mut found = false;
            for hour in 0..24 {
                let picture = Picture { spin: hour as f64 / 24.0 * TAU, ..picture(Body::Ceres, phase) };
                found |=
                    (-20..=20).any(|x| picture.look(x as f64 / 20.0, 0.05).is_some_and(|look| look.0 == '*'));
            }
            found
        };
        assert!(lamps(170.0) && !lamps(0.0));
    }
}
