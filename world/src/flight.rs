//! Расчёт перелёта: сколько лететь, сколько жечь и куда целиться.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::ships::{Place, ShipKind};
use crate::units::{Mass, Point, Time};

/// Двигатель корабля. У ионного и термоядерного рабочее тело – вода.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Drive {
    #[default]
    Methane,
    Ion,
    Fusion,
}

impl Drive {
    pub const ALL: [Drive; 3] = [Drive::Methane, Drive::Ion, Drive::Fusion];

    pub fn burns_water(self) -> bool {
        self != Drive::Methane
    }
}

/// Один перелёт по прямой. На самом деле курс слегка искривлён, на миллионе километров примерно на 4%:
/// поправку берёт на себя автопилот, а мы ею пренебрегаем.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leg {
    pub from: Point,
    pub to: Point,
    pub bound: Place,
    pub depart: Time,
    pub arrive: Time,
    /// Сколько длится разгон. Торможение длится столько же.
    #[serde(default = "methane_thrust")]
    pub thrust: Time,
    /// Сколько топлива списали при вылете. В старых сохранениях не записано.
    #[serde(default)]
    pub burn: Mass,
    /// Откуда вылетел: туда можно вернуться. `None` – он уже возвращается.
    #[serde(default)]
    pub origin: Option<Place>,
    /// Корабль повернул назад и до вылета обратно ещё тормозит.
    #[serde(default)]
    pub brake: Option<Brake>,
}

/// Торможение перед возвратом: кончается в начале обратного пути.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brake {
    pub from: Point,
    pub since: Time,
}

/// Разгон до крейсерской скорости. В старых сохранениях все летают только на метане.
fn methane_thrust() -> Time {
    CRUISE_SPEED * 1000 / THRUST_MM_S2
}

impl Leg {
    /// Где корабль сейчас: разгон, прямая, торможение.
    pub fn position(&self, now: Time) -> Point {
        if let Some(brake) = self.brake.as_ref().filter(|_| now < self.depart) {
            // Осталось до остановки – как квадрат оставшегося времени.
            let whole = (self.depart - brake.since).max(1) as i128;
            let left = (self.depart - now).clamp(0, self.depart - brake.since) as i128;
            let along = |a: i64, b: i64| b + ((a - b) as i128 * left * left / (whole * whole)) as i64;
            return Point::new(along(brake.from.x, self.from.x), along(brake.from.y, self.from.y));
        }
        let whole = (self.arrive - self.depart).max(1);
        let thrust = self.thrust.clamp(1, (whole / 2).max(1));
        let passed = now.clamp(self.depart, self.arrive) - self.depart;
        // Доля пути – `path / full`. Скорость растёт до единицы за время разгона.
        let full = 2 * thrust as i128 * (whole - thrust).max(1) as i128;
        let square = |time: Time| (time as i128).pow(2);
        let path = if passed < thrust {
            square(passed)
        } else if whole - passed < thrust {
            full - square(whole - passed)
        } else {
            thrust as i128 * (2 * passed - thrust) as i128
        };
        let along = |a: i64, b: i64| a + ((b - a) as i128 * path / full) as i64;
        Point::new(along(self.from.x, self.to.x), along(self.from.y, self.to.y))
    }
}

/// Время в пути: разгон, прямая, торможение.
pub fn travel_time(distance: i64) -> Time {
    let speed_up = CRUISE_SPEED * 1000 / THRUST_MM_S2;
    if distance >= CRUISE_SPEED * speed_up {
        distance / CRUISE_SPEED + speed_up
    } else {
        // Разогнаться до крейсерской скорости не успевает: 2·√(D/a).
        (4 * distance * 1000 / THRUST_MM_S2).isqrt()
    }
}

/// Горючее, с которым надо вылететь, чтобы прилететь с массой `arrival`.
/// На совсем коротких перелётах скорость и расход меньше, но для простоты считаем одинаково.
pub fn burn_to_arrive_with(arrival: Mass) -> Mass {
    arrival.part(BURN_PER_MILLE, 1000)
}

/// Сколько сгорит, если корабль вылетит с массой `departure`, считая горючее на борту.
pub fn burn_when_leaving_with(departure: Mass) -> Mass {
    departure.part(BURN_PER_MILLE, 1000 + BURN_PER_MILLE)
}

/// Расчёт одного перелёта.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flight {
    pub time: Time,
    /// Сколько длится разгон, столько же и торможение.
    pub thrust: Time,
    /// Горючее или вода на весь перелёт.
    pub burn: Mass,
}

/// Что выйдет, если вылететь с массой `mass` вместе с топливом.
pub fn flight(drive: Drive, kind: ShipKind, mass: Mass, distance: i64) -> Flight {
    let Some(Thruster { force, flow, cruise }) = thruster(drive, kind) else {
        let time = travel_time(distance);
        return Flight { time, thrust: methane_thrust().min(time / 2), burn: burn_when_leaving_with(mass) };
    };
    let with_mass = |mass: Mass| {
        // Миллиньютоны делят граммы на м/с².
        let grams = (mass.as_micrograms() / 1_000_000).max(1) as i128;
        let speed_up = (cruise as i128 * grams / force as i128).max(1) as Time;
        let (time, thrust) = if distance >= cruise * speed_up {
            (distance / cruise + speed_up, speed_up)
        } else {
            // 2·√(D/a): полпути разгон, полпути торможение.
            let time = (4 * distance as i128 * grams / force as i128).isqrt() as Time;
            (time, time / 2)
        };
        Flight { time, thrust, burn: Mass::micrograms(flow * 2 * thrust) }
    };
    // Масса в полёте тает. Считаем со средней, с формулой Циолковского это расходится меньше чем на 1%.
    with_mass(mass - with_mass(mass).burn.part(1, 2))
}

/// Место и время встречи с целью, которая сама движется: `target` говорит, где она будет, `travel` – сколько лететь.
pub fn intercept(
    from: Point,
    now: Time,
    travel: impl Fn(i64) -> Time,
    target: impl Fn(Time) -> Point,
) -> (Point, Time) {
    let mut arrive = now;
    // На метане приближение сходится за несколько шагов. Ионный корабль летит почти с той же скоростью, с какой дрейфует
    // цель, но с расстоянием его средняя скорость растёт, поэтому ошибка всё равно уменьшается хотя бы вдвое.
    for _ in 0..60 {
        let next = now + travel(from.distance(target(arrive)));
        if next == arrive {
            break;
        }
        arrive = next;
    }
    (target(arrive), arrive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rocks::drifted;
    use crate::units::{DAY, HOUR, MINUTE};

    #[test]
    fn half_a_million_km_is_six_days_and_a_million_is_twelve() {
        let days = |km: i64| travel_time(km * 1000) as f64 / DAY as f64;
        assert!((days(500_000) - 5.8).abs() < 0.1);
        assert!((days(1_000_000) - 11.6).abs() < 0.1);
    }

    #[test]
    fn short_hops_never_reach_cruise_speed() {
        assert_eq!(travel_time(0), 0);
        let longest_hop = travel_time(3_333_000);
        assert!((longest_hop - 2 * 55 * MINUTE).abs() < 2 * MINUTE, "{longest_hop}");
        assert!(longest_hop <= travel_time(3_334_000));
    }

    #[test]
    fn burn_follows_tsiolkovsky() {
        let expected = (2.0_f64 / 3.7).exp() - 1.0;
        assert!((BURN_PER_MILLE as f64 / 1000.0 - expected).abs() < 0.001);
        // Прилететь с 30 т – сжечь около 22 т.
        assert_eq!(burn_to_arrive_with(Mass::tons(30)), Mass::kg(21_510));
    }

    #[test]
    fn both_burn_formulas_agree() {
        let arrival = Mass::tons(28);
        let burn = burn_to_arrive_with(arrival);
        assert_eq!((burn - burn_when_leaving_with(arrival + burn)).whole_kg(), 0);
    }

    #[test]
    fn course_leads_the_target() {
        let start = Point::km(800_000, 0);
        let target = |time| drifted(start, 195_000, time);
        let (place, arrive) = intercept(Point::CERES, 0, travel_time, target);
        assert!(place.x > start.x);
        assert!((travel_time(place.distance(Point::CERES)) - arrive).abs() <= 1);
    }

    fn by_harvester(drive: Drive, tons: i64, km: i64) -> Flight {
        flight(drive, ShipKind::Harvester, Mass::tons(tons), km * 1000)
    }

    #[test]
    fn methane_flight_ignores_mass_but_not_in_burn() {
        let (light, heavy) =
            (by_harvester(Drive::Methane, 10, 1_000_000), by_harvester(Drive::Methane, 60, 1_000_000));
        assert_eq!((light.time, light.thrust), (travel_time(1_000_000_000), 3333));
        assert_eq!(light.time, heavy.time);
        assert_eq!(heavy.burn, burn_when_leaving_with(Mass::tons(60)));
    }

    #[test]
    fn ion_flight_is_long_cheap_and_depends_on_cargo() {
        let days = |tons, km| by_harvester(Drive::Ion, tons, km).time as f64 / DAY as f64;
        assert!((days(10, 1_000_000) - 33.5).abs() < 0.7);
        assert!((days(30, 1_000_000) - 58.1).abs() < 0.7);
        assert!((days(30, 500_000) - 41.1).abs() < 0.7);
        assert!((750..800).contains(&by_harvester(Drive::Ion, 30, 1_000_000).burn.whole_kg()));
        // На модуле ток дают его собственные панели, их вдвое больше.
        let module = flight(Drive::Ion, ShipKind::Module, Mass::tons(60), 1_000_000_000);
        assert!((module.time - by_harvester(Drive::Ion, 30, 1_000_000).time).abs() < HOUR);
    }

    #[test]
    fn fusion_flight_takes_days_and_cruises() {
        let heavy = by_harvester(Drive::Fusion, 31, 1_000_000);
        assert!((heavy.time as f64 / DAY as f64 - 3.7).abs() < 0.2, "{heavy:?}");
        assert!(heavy.thrust * 2 < heavy.time);
        assert!(by_harvester(Drive::Fusion, 11, 1_000_000).time < 3 * DAY);
    }

    #[test]
    fn water_burn_agrees_with_tsiolkovsky() {
        for (drive, exhaust) in [(Drive::Ion, 30_000.0), (Drive::Fusion, 50_000.0)] {
            for (tons, km) in [(10, 200_000), (30, 1_000_000), (60, 3_000_000)] {
                let found = by_harvester(drive, tons, km);
                let speed = km as f64 * 1000.0 / (found.time - found.thrust) as f64;
                let expected = 1000.0 * tons as f64 * (1.0 - (-2.0 * speed / exhaust).exp());
                let burn = found.burn.whole_kg() as f64;
                assert!((burn / expected - 1.0).abs() < 0.01, "{drive:?} {tons} т: {burn} и {expected}");
            }
        }
    }

    #[test]
    fn slow_ship_still_meets_a_rock_that_runs_away() {
        let start = Point::km(1_000_000, 0);
        let target = |time| drifted(start, 195_000, time);
        let travel = |distance| flight(Drive::Ion, ShipKind::Harvester, Mass::tons(30), distance).time;
        let (place, arrive) = intercept(Point::CERES, 0, travel, target);
        assert!((travel(place.distance(Point::CERES)) - arrive).abs() <= 1);
    }

    #[test]
    fn ship_speeds_up_and_slows_down_on_the_map() {
        let leg = Leg {
            from: Point::CERES,
            to: Point::km(1000, 0),
            bound: Place::Ceres,
            depart: 0,
            arrive: 1000,
            thrust: 500,
            burn: Mass::ZERO,
            origin: None,
            brake: None,
        };
        let km = |now| leg.position(now).x / 1000;
        assert_eq!([0, 250, 500, 750, 1000].map(km), [0, 125, 500, 875, 1000]);
        let coasting = Leg { thrust: 100, ..leg.clone() };
        assert_eq!([100, 500, 900].map(|now| coasting.position(now).x), [55_555, 500_000, 944_444]);
    }
}
