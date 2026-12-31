//! Где на небе Церера и планеты и что о них рассказать.
//!
//! Орбиты настоящие: эллипсы с элементами на 2000 год, без возмущений. Модуль живёт рядом с Церерой, поэтому на планеты
//! он смотрит из её места. Мир всего этого не знает: на добычу и бой планеты не влияют.

use world::{Body, DAY, Point, Time, View};

/// Игра начинается 1 января 2074 года, это столько суток от полудня 1 января 2000-го. На экране этой даты нет.
const START: f64 = 27_028.5;
/// Ближе к Солнцу телескоп не наводят, градусы.
const NEAREST_TO_SUN: f64 = 3.0;
/// Столько метровое зеркало ещё различает, угловые секунды.
const SHARPNESS: f64 = 0.14;
/// Дальше чем на столько суток вперёд появление планеты не ищем.
const LOOK_AHEAD: i64 = 400;

const AU: f64 = 149_597_870_700.0;
const LIGHT: f64 = 299_792_458.0;

type Vector = [f64; 3];

fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vector, b: Vector) -> Vector {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn minus(a: Vector, b: Vector) -> Vector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn unit(a: Vector) -> Vector {
    let length = dot(a, a).sqrt();
    a.map(|side| side / length)
}

fn angle(a: Vector, b: Vector) -> f64 {
    dot(unit(a), unit(b)).clamp(-1.0, 1.0).acos().to_degrees()
}

/// Угол от -180 до 180.
fn turn(angle: f64) -> f64 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

/// Большая полуось (а. е.), эксцентриситет и углы в градусах: наклон, восходящий узел, перигелий и средняя долгота
/// в полдень 1 января 2000 года.
fn orbit(body: Body) -> [f64; 6] {
    match body {
        Body::Ceres => [2.7675, 0.0758, 10.593, 80.329, 152.851, 160.934],
        Body::Mercury => [0.38710, 0.20563, 7.005, 48.331, 77.456, 252.251],
        Body::Venus => [0.72333, 0.00677, 3.395, 76.680, 131.533, 181.980],
        Body::Earth => [1.0, 0.01671, 0.0, 0.0, 102.947, 100.464],
        Body::Mars => [1.52366, 0.09341, 1.851, 49.579, 336.041, 355.453],
        Body::Jupiter => [5.20336, 0.04839, 1.305, 100.556, 14.754, 34.404],
        Body::Saturn => [9.53707, 0.05415, 2.484, 113.715, 92.432, 49.944],
        Body::Uranus => [19.1913, 0.04717, 0.770, 74.230, 170.964, 313.232],
        Body::Neptune => [30.069, 0.00859, 1.769, 131.722, 44.971, 304.880],
    }
}

/// Место относительно Солнца, а. е., оси эклиптические. `days` – от полудня 1 января 2000 года.
fn place(body: Body, days: f64) -> Vector {
    let [axis, oval, tilt, node, near, start] = orbit(body);
    let year = 365.25636 * axis.powf(1.5);
    let mean = turn(start - near + 360.0 * days / year).to_radians();
    let mut centre = mean;
    for _ in 0..8 {
        centre -= (centre - oval * centre.sin() - mean) / (1.0 - oval * centre.cos());
    }
    let (x, y) = (axis * (centre.cos() - oval), axis * (1.0 - oval * oval).sqrt() * centre.sin());
    let (turn_sin, turn_cos) = (near - node).to_radians().sin_cos();
    let (node_sin, node_cos) = node.to_radians().sin_cos();
    let (tilt_sin, tilt_cos) = tilt.to_radians().sin_cos();
    let (along, across) = (x * turn_cos - y * turn_sin, x * turn_sin + y * turn_cos);
    [
        along * node_cos - across * tilt_cos * node_sin,
        along * node_sin + across * tilt_cos * node_cos,
        across * tilt_sin,
    ]
}

/// Каким тело видно от модуля.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    /// Место на небе в тех же градусах, что и всё остальное: Солнце внизу карты, то есть на -90.
    pub around: f64,
    pub above: f64,
    /// Метры.
    pub distance: i64,
    /// Угол от Солнца, градусы.
    pub from_sun: f64,
    /// Угол между Солнцем и нами, если смотреть с самого тела: 0 – видно весь день, 180 – только ночь.
    pub phase: f64,
    /// Насколько кольца Сатурна раскрыты: синус угла, с плюсом – видна северная сторона.
    pub rings: f64,
}

impl Sight {
    pub fn is_hidden(&self) -> bool {
        self.from_sun < NEAREST_TO_SUN
    }

    /// Какая часть диска освещена, %.
    pub fn lit(&self) -> i64 {
        ((1.0 + self.phase.to_radians().cos()) * 50.0).round() as i64
    }

    /// Солнце от тела справа, если смотреть на небо.
    pub fn sun_on_right(&self) -> bool {
        turn(-90.0 - self.around) > 0.0
    }

    /// Сколько деталей поместится поперёк диска.
    pub fn details(&self, body: Body) -> f64 {
        let size = diameter_km(body) * 1000.0 / self.distance.max(1) as f64;
        size.to_degrees() * 3600.0 / SHARPNESS
    }

    /// Сколько секунд сюда идёт свет.
    pub fn light_time(&self) -> Time {
        (self.distance as f64 / LIGHT) as Time
    }
}

/// `None` – мы на этом теле стоим.
pub fn sight(view: &View, body: Body) -> Option<Sight> {
    match body {
        Body::Ceres => ceres_sight(view.module().place),
        _ => Some(planet_sight(body, START + view.time as f64 / DAY as f64)),
    }
}

fn ceres_sight(here: Point) -> Option<Sight> {
    let distance = here.distance(Point::CERES);
    if distance == 0 {
        return None;
    }
    let around = (-here.y as f64).atan2(-here.x as f64).to_degrees();
    // Солнце очень далеко, поэтому с Цереры и от нас оно в одной стороне.
    let from_sun = turn(around + 90.0).abs();
    Some(Sight { around, above: 0.0, distance, from_sun, phase: from_sun_to_phase(from_sun), rings: 0.0 })
}

/// Тело между нами и далёким Солнцем повёрнуто к нам ночью.
fn from_sun_to_phase(from_sun: f64) -> f64 {
    180.0 - from_sun
}

fn planet_sight(body: Body, days: f64) -> Sight {
    let (here, there) = (place(Body::Ceres, days), place(body, days));
    let away = minus(there, here);
    // Оси: к Солнцу, вперёд по его кругу и на север от плоскости орбиты Цереры.
    let north = unit(cross(here, place(Body::Ceres, days + 1.0)));
    let sun = unit(here.map(|side| -side));
    let ahead = cross(north, sun);
    // Карта нарисована с юга, а небо – как его видно изнутри, севером вверх. В обоих случаях долгота растёт влево.
    let around = turn(-90.0 - dot(away, ahead).atan2(dot(away, sun)).to_degrees());
    let above = dot(unit(away), north).asin().to_degrees();
    // Северный полюс Сатурна, он же ось колец.
    let (lat, lon) = (61.95_f64.to_radians(), 79.5_f64.to_radians());
    let pole = [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()];
    Sight {
        around,
        above,
        distance: (dot(away, away).sqrt() * AU) as i64,
        from_sun: angle(sun, away),
        phase: angle(there, away),
        rings: -dot(pole, unit(away)),
    }
}

/// Через сколько суток тело выйдет из-за Солнца. `None` – нескоро.
pub fn days_hidden(view: &View, body: Body) -> Option<i64> {
    if body == Body::Ceres {
        return None;
    }
    let now = START + view.time as f64 / DAY as f64;
    (1..=LOOK_AHEAD).find(|days| !planet_sight(body, now + *days as f64).is_hidden())
}

fn diameter_km(body: Body) -> f64 {
    match body {
        Body::Ceres => 939.0,
        Body::Mercury => 4_879.0,
        Body::Venus => 12_104.0,
        Body::Earth => 12_742.0,
        Body::Mars => 6_779.0,
        Body::Jupiter => 139_820.0,
        Body::Saturn => 116_460.0,
        Body::Uranus => 50_724.0,
        Body::Neptune => 49_244.0,
    }
}

pub fn name(body: Body) -> &'static str {
    match body {
        Body::Ceres => "Церера",
        Body::Mercury => "Меркурий",
        Body::Venus => "Венера",
        Body::Earth => "Земля",
        Body::Mars => "Марс",
        Body::Jupiter => "Юпитер",
        Body::Saturn => "Сатурн",
        Body::Uranus => "Уран",
        Body::Neptune => "Нептун",
    }
}

/// За сколько тело поворачивается вокруг оси.
pub fn day_length(body: Body) -> &'static str {
    match body {
        Body::Ceres => "9 ч 4 мин",
        Body::Mercury => "58 сут 15 ч",
        Body::Venus => "243 сут",
        Body::Earth => "23 ч 56 мин",
        Body::Mars => "24 ч 37 мин",
        Body::Jupiter => "9 ч 56 мин",
        Body::Saturn => "10 ч 33 мин",
        Body::Uranus => "17 ч 14 мин",
        Body::Neptune => "16 ч 7 мин",
    }
}

/// Что приходит в голову, когда туда смотришь. Каждые сутки другое.
pub fn remark(body: Body, time: Time) -> &'static str {
    let lines: &[&str] = match body {
        Body::Ceres => &[
            "Белые пятна – это соль. Рассола внутри хватит на всех",
            "На ночной стороне горит свет. Кто-то опять не выключил",
            "Очередь в бухгалтерию отсюда не видна, но чувствуется",
            "Круглая, серая и на неделю вокруг единственная цивилизация",
        ],
        Body::Mercury => &[
            "Год короче квартала. Отчётность там, наверное, кошмар",
            "Весь в кратерах. Близость к начальству даром не проходит",
            "Маленький и жареный. Держится бодро",
        ],
        Body::Venus => &[
            "Сплошные облака. Под ними плюс 460 и дожди из кислоты. А тут просто холодно",
            "Один оборот длиннее года. Понедельник там – это надолго",
            "Ярче всех и ничего не показывает. Знаем таких",
        ],
        Body::Earth => &[
            "Голубая. Вся ваша прошлая жизнь – в этом кружке",
            "Где-то там ваш старый стул. На нём уже сидит ИИ",
            "Облачно. Зонт вы, кажется, забыли там",
            "Отсюда не видно ни пробок, ни дедлайнов",
            "Никто не машет. Или свет ещё не дошёл",
            "Там трава. Просто растёт, и никто не платит за неё кислородом",
            "Кто-то сейчас смотрит вверх и не знает, что вы смотрите вниз",
        ],
        Body::Mars => &[
            "Красный, потому что ржавый. Железа целая планета, а продать некому",
            "Полярная шапка на месте. Валенок к ней не видно",
            "Пыльно. Кто-то опять не закрыл пустыню",
        ],
        Body::Jupiter => &[
            "Буре несколько сотен лет. Прогноз прежний",
            "Тяжелее всех остальных планет, вместе взятых. Вопрос о весе считает неуместным",
            "Полосы – это облака. Садиться некуда",
        ],
        Body::Saturn => &[
            "Кольца почти целиком из льда. И никто не бурит",
            "Легче воды. Проверить не в чем",
            "Кольца тоньше километра. А вид делают на всю систему",
        ],
        Body::Uranus => &[
            "Лежит на боку. Не будить",
            "Облака пахнут тухлыми яйцами. Спасибо, что далеко",
            "Ровный и голубоватый. Смотреть не на что, но красиво",
        ],
        Body::Neptune => &[
            "Ветер там быстрее звука. Отсюда тихо",
            "Сначала его вычислили на бумаге, а потом нашли. С гайками бы так",
            "Дальше планет нет. Дальше только соседи по-настоящему",
        ],
    };
    lines[(time / DAY) as usize % lines.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_conjunctions_come_out() {
        // 21 декабря 2020 года Юпитер и Сатурн сошлись на небе Земли, а 6 июня 2012-го Венера прошла по диску Солнца.
        let seen = |body, days| minus(place(body, days), place(Body::Earth, days));
        let great = angle(seen(Body::Jupiter, 7660.0), seen(Body::Saturn, 7660.0));
        assert!(great < 0.6, "{great}");
        let sun = place(Body::Earth, 4539.6).map(|side| -side);
        assert!(angle(seen(Body::Venus, 4539.6), sun) < 0.4);
        // Противостояния Цереры: 27 ноября 2021-го, 21 марта 2023-го и 6 июля 2024-го. В этот день она дальше всего от Солнца.
        for day in [8001, 8480, 8953] {
            let from_sun = |day: i64| {
                let sun = place(Body::Earth, day as f64).map(|side| -side);
                angle(seen(Body::Ceres, day as f64), sun)
            };
            let best = (day - 60..day + 60).max_by(|one, other| from_sun(*one).total_cmp(&from_sun(*other)));
            assert!((best.unwrap() - day).abs() <= 2, "{day}: {best:?}");
        }
    }

    #[test]
    fn earth_stays_near_the_sun_and_hides_for_weeks() {
        let mut hidden = Vec::new();
        for day in 0..3000 {
            let earth = planet_sight(Body::Earth, START + day as f64);
            assert!(earth.from_sun < 24.0);
            let away = earth.distance as f64 / AU;
            assert!((1.5..4.1).contains(&away), "{away}");
            match hidden.last_mut() {
                Some((_, end)) if earth.is_hidden() && *end == day => *end += 1,
                _ if earth.is_hidden() => hidden.push((day, day + 1)),
                _ => {}
            }
        }
        assert!(hidden[0].0 > 300, "в начале игры Землю видно");
        assert!((8..=14).contains(&hidden.len()), "{hidden:?}");
        assert!(hidden.iter().all(|(start, end)| end - start < 35), "{hidden:?}");
    }

    #[test]
    fn near_planets_show_a_crescent_and_far_ones_do_not() {
        let phases = |body| -> Vec<i64> {
            (0..100).map(|week| planet_sight(body, START + week as f64 * 7.0).lit()).collect()
        };
        assert!(phases(Body::Earth).into_iter().any(|lit| lit < 20));
        assert!(phases(Body::Earth).into_iter().any(|lit| lit > 90));
        assert!(phases(Body::Saturn).into_iter().all(|lit| lit > 95));
    }

    #[test]
    fn planets_drift_with_the_stars() {
        // Далёкая планета почти стоит среди звёзд, а звёзды за сутки сдвигаются на 0,214° вправо.
        let at = |day: f64| planet_sight(Body::Neptune, START + day).around;
        let moved = turn(at(365.0) - at(0.0)) / 365.0;
        assert!((0.1..0.3).contains(&moved), "{moved}");
    }

    #[test]
    fn ceres_shows_its_night_when_the_sun_is_behind_it() {
        // Солнце внизу карты.
        let above = ceres_sight(Point::new(0, 1_000_000_000)).unwrap();
        assert!(above.is_hidden() && above.lit() == 0);
        let below = ceres_sight(Point::new(0, -1_000_000_000)).unwrap();
        assert!(!below.is_hidden() && below.lit() == 100);
        assert!(ceres_sight(Point::CERES).is_none());
    }

    #[test]
    fn remarks_fit_the_journal() {
        for body in Body::ALL {
            for day in 0..8 {
                assert!(remark(body, day * DAY).chars().count() <= 90);
            }
        }
    }
}
