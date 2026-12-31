//! Снимок астероида. На самом деле это модель: стометровый камень с такого расстояния – точка, но по тому, как меняется
//! его блеск при вращении, форму можно восстановить. Надёжно – только выпуклую, поэтому кратеров нет.
//!
//! Форма и пятна зависят только от номера камня. Пятна показывают состав, который старатель уже знает, а где именно
//! они лежат – только для вида: в жизни такие различия с большого расстояния почти не видны. Это упрощение.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use world::balance::CATALOGUE_DRIFT_ERROR;
use world::{Good, RockId, RockKind, RockView, View};

use crate::format::{capitalize, distance, good, rock_kind};
use crate::menu;
use crate::portrait::good_look;
use crate::sky::scramble;

/// Дальше этого от середины не выступает ни один угол, если длинная полуось – единица.
const EXTENT: f64 = 1.12;
/// Модель поворачивается целиком за столько настоящих секунд.
const TURN: f64 = 14.0;
/// Свет падает слева сверху и немного из-за спины.
const LIGHT: Vector = [-0.55, 0.45, 0.70];
/// Темнее этого – ночная сторона.
const NIGHT: f64 = 0.08;

type Vector = [f64; 3];

fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: Vector) -> Vector {
    let length = dot(a, a).sqrt();
    a.map(|side| side / length)
}

/// Поворот вокруг вертикали.
fn turned(a: Vector, angle: f64) -> Vector {
    let (sin, cos) = angle.sin_cos();
    [a[0] * cos + a[2] * sin, a[1], a[2] * cos - a[0] * sin]
}

/// Случайное, но для этого камня всегда одинаковое число от 0 до 1.
fn chance(id: RockId, salt: u64) -> f64 {
    (scramble(id.0 as u64, 1000 + salt) % 100_000) as f64 / 100_000.0
}

/// Случайное направление, равномерно по сфере.
fn anywhere(id: RockId, salt: u64) -> Vector {
    let height = chance(id, salt) * 2.0 - 1.0;
    let (sin, cos) = (chance(id, salt + 500) * std::f64::consts::TAU).sin_cos();
    let radius = (1.0 - height * height).sqrt();
    [radius * cos, height, radius * sin]
}

/// Выпуклое тело: то, что осталось от пространства после нескольких срезов.
struct Model {
    /// Нормаль среза и его расстояние от середины.
    faces: Vec<(Vector, f64)>,
    /// Пятна: что, где середина и косинус размера.
    spots: Vec<(Good, Vector, f64)>,
}

/// Сколько пятен каждого сырья и какого размера. Первые закрывают следующие.
fn spots(kind: Option<RockKind>) -> &'static [(Good, u64, f64)] {
    match kind {
        Some(RockKind::RichCarbon) => &[(Good::Hydrocarbons, 3, 0.88), (Good::Water, 5, 0.80)],
        Some(RockKind::Metal) => &[(Good::Nickel, 3, 0.93), (Good::Iron, 7, 0.78)],
        Some(RockKind::Icy) => &[(Good::Water, 9, 0.76)],
        Some(RockKind::DryCarbon | RockKind::Stony) | None => &[],
    }
}

/// Размеры по трём осям, длинная – единица.
fn axes(id: RockId) -> Vector {
    [1.0, 0.55 + 0.4 * chance(id, 1), 0.55 + 0.4 * chance(id, 2)]
}

impl Model {
    fn new(one: &RockView) -> Model {
        let id = one.chart.rock;
        let axes = axes(id);
        let face = |normal: Vector, depth: f64| {
            // Срез растянутого тела: чем длиннее ось, тем он дальше.
            let far = [0, 1, 2].map(|axis| normal[axis] * axes[axis]);
            (normal, dot(far, far).sqrt() * depth)
        };
        let random = (0..34).map(|salt| face(anywhere(id, 10 + salt), 0.78 + 0.22 * chance(id, 100 + salt)));
        // Срезы со всех сторон куба, рёбер и вершин: без них из камня мог бы торчать длинный угол.
        let sides = (0..27).filter(|side| *side != 13).map(|side: i32| {
            let normal = [side % 3 - 1, side / 3 % 3 - 1, side / 9 - 1].map(f64::from);
            face(unit(normal), 1.0)
        });
        let mut found = Vec::new();
        for (index, (what, count, size)) in spots(one.chart.kind).iter().enumerate() {
            // Выбранное до конца больше не видно.
            if one.chart.deposit.as_ref().is_some_and(|deposit| deposit[*what].is_zero()) {
                continue;
            }
            found
                .extend((0..*count).map(|spot| (*what, anywhere(id, 200 + index as u64 * 20 + spot), *size)));
        }
        Model { faces: random.chain(sides).collect(), spots: found }
    }

    /// Что видно в точке экрана: освещённость и сырьё. `None` – там небо.
    fn look(&self, x: f64, y: f64, angle: f64) -> Option<(f64, Option<Good>)> {
        // Поворачиваем не камень, а взгляд. Луч идёт от зрителя, то есть вниз по z.
        let (eye, ray) = (turned([x, y, 0.0], angle), turned([0.0, 0.0, 1.0], angle));
        let (mut front, mut back) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut facing = ray;
        for (normal, far) in &self.faces {
            let (slope, room) = (dot(*normal, ray), far - dot(*normal, eye));
            if slope.abs() < 1e-9 {
                if room < 0.0 {
                    return None;
                }
            } else if slope > 0.0 {
                if room / slope < front {
                    (front, facing) = (room / slope, *normal);
                }
            } else {
                back = back.max(room / slope);
            }
        }
        if front < back {
            return None;
        }
        let light = dot(facing, turned(unit(LIGHT), angle)).max(0.0);
        let place = unit([0, 1, 2].map(|axis| eye[axis] + ray[axis] * front));
        let spot = self.spots.iter().find(|(_, middle, size)| dot(*middle, place) > *size);
        Some((light, spot.map(|(what, ..)| *what)))
    }
}

/// Есть ли что показать: камень хоть раз видели в телескоп или вблизи. Старый каталог о форме не говорит.
pub fn is_known(one: &RockView) -> bool {
    one.chart.drift_error < CATALOGUE_DRIFT_ERROR
}

/// Период вращения, десятые доли часа. Быстрее 2,2 ч камни крупнее двухсот метров почти не вращаются, их разорвало бы,
/// а медленнее 8 ч спектрометр не успел бы осмотреть со всех сторон.
fn period(id: RockId) -> u64 {
    23 + scramble(id.0 as u64, 7) % 56
}

fn shape(id: RockId) -> &'static str {
    let [_, height, depth] = axes(id);
    match (height + depth) / 2.0 {
        average if average > 0.84 => "Почти круглый. Для астероида это редкость",
        _ if height < 0.68 && depth > 0.8 => "Плоский, как блин",
        average if average < 0.68 => "Вытянутый, как валенок",
        _ => "Похож на картофелину, как и положено",
    }
}

/// `clock` – настоящее время без пауз, по нему камень вращается.
pub fn draw(frame: &mut Frame, area: Rect, view: &View, one: &RockView, clock: Duration) {
    let [picture, text] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(34)]).spacing(1).areas(area);
    draw_model(frame, picture, one, clock);
    frame.render_widget(Paragraph::new(facts(view, one)).fg(Color::Gray).wrap(Wrap { trim: true }), text);
}

fn draw_model(frame: &mut Frame, area: Rect, one: &RockView, clock: Duration) {
    let model = Model::new(one);
    let angle = clock.as_secs_f64() / TURN * std::f64::consts::TAU;
    // Клетка вдвое выше своей ширины. Длинная ось помещается в любом повороте.
    let row = EXTENT * (2.0 / area.height.max(1) as f64).max(4.0 / area.width.max(1) as f64);
    for y in 0..area.height {
        for x in 0..area.width {
            let right = (x as f64 + 0.5 - area.width as f64 / 2.0) * row / 2.0;
            let up = (area.height as f64 / 2.0 - y as f64 - 0.5) * row;
            let Some((light, spot)) = model.look(right, up, angle) else { continue };
            let (symbol, color) = match spot {
                _ if light < NIGHT => ('░', Color::DarkGray),
                Some(what) => good_look(what),
                None if light < 0.4 => ('▒', Color::DarkGray),
                None if light < 0.75 => ('▒', Color::Gray),
                None => ('▓', Color::Gray),
            };
            if let Some(cell) = frame.buffer_mut().cell_mut((area.x + x, area.y + y)) {
                cell.set_char(symbol).set_fg(color);
            }
        }
    }
}

fn facts(view: &View, one: &RockView) -> Vec<Line<'static>> {
    let id = one.chart.rock;
    let mut lines = vec![Line::from(capitalize(rock_kind(one.chart.kind)).fg(Color::White))];
    let kinds = spots(one.chart.kind);
    for (what, ..) in kinds {
        let (symbol, color) = good_look(*what);
        let gone = one.chart.deposit.as_ref().is_some_and(|deposit| deposit[*what].is_zero());
        let name =
            if gone { format!("{}: выбрано всё", good(*what)) } else { good(*what).to_string() };
        lines.push(Line::from(vec![format!("{symbol}{symbol} ").fg(color), name.into()]));
    }
    match one.chart.kind {
        None => lines.push(Line::from("Из чего он, скажет спектрометр")),
        Some(_) if kinds.is_empty() => lines.push(Line::from("Ничего полезного. Просто камень")),
        Some(_) => {}
    }
    lines.push(Line::default());
    lines.push(Line::from(shape(id)));
    let period = period(id);
    lines.push(Line::from(format!("Сутки здесь длятся {},{} ч", period / 10, period % 10)));
    let away = one.place.distance(view.module().place);
    lines.push(Line::from(if away < 1000 {
        "Вы на нём живёте".to_string()
    } else {
        format!("До модуля {}", distance(away))
    }));
    lines.push(Line::from(format!("Видели: {}", menu::seen(view, one))));
    lines.push(Line::default());
    lines.push(Line::from("Это модель: форму вычислили по тому, как меняется блеск".fg(Color::DarkGray)));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use std::collections::BTreeSet;

    /// Какое сырьё видно за полный оборот и всегда ли в середине камень, а по углам небо.
    fn seen(one: &RockView) -> BTreeSet<char> {
        let model = Model::new(one);
        let mut goods = BTreeSet::new();
        for step in 0..24 {
            let angle = step as f64 / 24.0 * std::f64::consts::TAU;
            assert!(model.look(0.0, 0.0, angle).is_some());
            assert!(model.look(EXTENT, 0.0, angle).is_none() && model.look(0.0, EXTENT, angle).is_none());
            for y in -9..=9 {
                for x in -9..=9 {
                    if let Some((_, Some(what))) = model.look(x as f64 / 10.0, y as f64 / 10.0, angle) {
                        goods.insert(good_look(what).0);
                    }
                }
            }
        }
        goods
    }

    #[test]
    fn spots_show_exactly_what_is_known() {
        let mut one = Game::new(812).view().rocks[1].clone();
        for number in 0..40 {
            one.chart.rock = RockId(1000 + number * 37);
            one.chart.deposit = None;
            for (kind, goods) in [
                (None, ""),
                (Some(RockKind::Stony), ""),
                (Some(RockKind::Icy), "~"),
                (Some(RockKind::RichCarbon), "%~"),
                (Some(RockKind::Metal), "#*"),
            ] {
                one.chart.kind = kind;
                assert_eq!(seen(&one), goods.chars().collect(), "{:?} {kind:?}", one.chart.rock);
            }
        }
        // На выбранном до конца камне пятен нет.
        one.chart.deposit = Some(world::Stock::default());
        assert!(seen(&one).is_empty());
    }

    #[test]
    fn old_catalogue_has_no_pictures() {
        let view = Game::new(812).view();
        let known = view.rocks.iter().filter(|one| is_known(one)).count();
        assert_eq!(known, 1, "только камень, на котором мы живём");
    }

    #[test]
    fn day_length_is_plausible() {
        assert!((0..2000).all(|id| (23..=78).contains(&period(RockId(id)))));
    }
}
