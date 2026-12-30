//! Расчёт перелёта: сколько лететь, сколько жечь и куда целиться.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::ships::Place;
use crate::units::{Mass, Point, Time};

/// Один перелёт по прямой. На самом деле курс слегка искривлён, на миллионе километров примерно на 4%:
/// поправку берёт на себя автопилот, а мы ею пренебрегаем.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leg {
    pub from: Point,
    pub to: Point,
    pub bound: Place,
    pub depart: Time,
    pub arrive: Time,
}

impl Leg {
    /// Где корабль сейчас. Для карты достаточно равномерного движения: разгон занимает меньше часа.
    pub fn position(&self, now: Time) -> Point {
        let whole = (self.arrive - self.depart).max(1) as i128;
        let passed = (now.clamp(self.depart, self.arrive) - self.depart) as i128;
        let along = |a: i64, b: i64| a + ((b - a) as i128 * passed / whole) as i64;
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

/// Время и место встречи с целью, которая сама движется: `target` говорит, где она будет.
pub fn intercept(from: Point, now: Time, target: impl Fn(Time) -> Point) -> (Point, Time) {
    let mut arrive = now;
    // Цели дрейфуют в пять с лишним раз медленнее корабля, поэтому приближение сходится быстро.
    for _ in 0..12 {
        arrive = now + travel_time(from.distance(target(arrive)));
    }
    (target(arrive), arrive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rocks::drifted;
    use crate::units::{DAY, MINUTE};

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
        let (place, arrive) = intercept(Point::CERES, 0, target);
        assert!(place.x > start.x);
        assert!((travel_time(place.distance(Point::CERES)) - arrive).abs() <= 1);
    }
}
