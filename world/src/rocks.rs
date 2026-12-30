//! Астероиды: из чего они и как дрейфуют.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::dice::{BILLION, Dice};
use crate::goods::{Good, Stock};
use crate::units::{Mass, Point, Time};

/// Номер астероида, он же имя: `A-4471`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RockId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RockKind {
    /// Углистый сухой.
    DryCarbon,
    /// Углистый богатый: вода в глинах и углеводороды.
    RichCarbon,
    /// Каменный.
    Stony,
    /// Железо-никелевый.
    Metal,
    /// Ледяной.
    Icy,
}

impl RockKind {
    fn random(dice: &mut Dice) -> RockKind {
        let mut roll = dice.between(1, 100);
        for (kind, percent) in ROCK_KINDS {
            roll -= percent;
            if roll <= 0 {
                return kind;
            }
        }
        unreachable!("доли видов в сумме дают 100")
    }

    fn deposit(self, dice: &mut Dice) -> Stock {
        let mut stock = Stock::default();
        let mut tons = |(low, high): (i64, i64)| Mass::tons(dice.between(low, high));
        match self {
            RockKind::DryCarbon | RockKind::Stony => {}
            RockKind::RichCarbon => {
                stock[Good::Water] = tons(RICH_WATER_TONS);
                stock[Good::Hydrocarbons] = tons(RICH_HYDROCARBON_TONS);
            }
            RockKind::Metal => {
                stock[Good::Iron] = tons(METAL_IRON_TONS);
                stock[Good::Nickel] = stock[Good::Iron].part(1, IRON_PER_NICKEL);
            }
            RockKind::Icy => stock[Good::Water] = tons(ICY_WATER_TONS),
        }
        stock
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rock {
    pub id: RockId,
    pub kind: RockKind,
    /// Сколько ещё можно добыть.
    pub deposit: Stock,
    origin: Point,
    since: Time,
}

/// Скорость дрейфа вдоль орбиты, мм/с: ближе к Солнцу вперёд, дальше – назад.
pub fn drift_mm_s(y: i64) -> i64 {
    -y * DRIFT_M_S_PER_MILLION_KM / 1_000_000
}

pub fn drifted(from: Point, drift_mm_s: i64, seconds: Time) -> Point {
    Point::new(from.x + drift_mm_s * seconds / 1000, from.y)
}

impl Rock {
    pub(crate) fn new(id: RockId, kind: RockKind, place: Point, now: Time, dice: &mut Dice) -> Rock {
        let deposit = kind.deposit(dice);
        Rock { id, kind, deposit, origin: place, since: now }
    }

    /// Камень, который уже был в области, когда началась игра.
    pub(crate) fn scattered(id: RockId, now: Time, dice: &mut Dice) -> Rock {
        let place = loop {
            let place = Point::new(
                dice.between(-REGION_RADIUS, REGION_RADIUS),
                dice.between(-REGION_RADIUS, REGION_RADIUS),
            );
            if (CLEAR_OF_CERES..REGION_RADIUS).contains(&place.distance(Point::CERES)) {
                break place;
            }
        };
        let kind = RockKind::random(dice);
        Rock::new(id, kind, place, now, dice)
    }

    /// Камень, который входит в область с края. Чем дальше от орбиты Цереры, тем быстрее дрейф и тем чаще
    /// оттуда приходят, поэтому `y` – больший из двух бросков.
    pub(crate) fn entering(id: RockId, now: Time, dice: &mut Dice) -> Rock {
        let limit = REGION_RADIUS * 95 / 100;
        let depth = dice.between(1, limit).max(dice.between(1, limit));
        let y = if dice.happens(BILLION / 2) { depth } else { -depth };
        let half_chord = ((REGION_RADIUS as i128).pow(2) - (y as i128).pow(2)).isqrt() as i64 - 1000;
        let x = if drift_mm_s(y) > 0 { -half_chord } else { half_chord };
        let kind = RockKind::random(dice);
        Rock::new(id, kind, Point::new(x, y), now, dice)
    }

    pub fn drift_mm_s(&self) -> i64 {
        drift_mm_s(self.origin.y)
    }

    pub fn position(&self, now: Time) -> Point {
        drifted(self.origin, self.drift_mm_s(), now - self.since)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::DAY;

    #[test]
    fn kinds_add_up_to_a_hundred_percent() {
        assert_eq!(ROCK_KINDS.iter().map(|(_, percent)| percent).sum::<i64>(), 100);
    }

    #[test]
    fn drift_follows_kepler() {
        // Сдвиг скорости круговых орбит: 1,5·Ω на единицу расстояния, год Цереры – 4,6 земного.
        let omega = std::f64::consts::TAU / (4.6 * 365.25 * DAY as f64);
        let expected_mm_s = 1.5 * omega * 1e9 * 1000.0;
        let sunward = drift_mm_s(-1_000_000_000) as f64;
        assert!((sunward / expected_mm_s - 1.0).abs() < 0.01, "{sunward} {expected_mm_s}");
        assert!(drift_mm_s(1_000_000_000) < 0, "дальше от Солнца – отстаёт");
    }

    #[test]
    fn rock_at_the_edge_drifts_seventeen_thousand_km_a_day() {
        let mut dice = Dice::new(1);
        let start = Point::km(0, -3_000_000);
        let rock = Rock::new(RockId(1), RockKind::Stony, start, 0, &mut dice);
        let moved_km = rock.position(DAY).distance(start) / 1000;
        assert!((16_500..17_500).contains(&moved_km), "{moved_km}");
    }

    #[test]
    fn metal_rock_has_ten_times_less_nickel() {
        let rock = Rock::new(RockId(1), RockKind::Metal, Point::km(1, 1), 0, &mut Dice::new(3));
        assert_eq!(rock.deposit[Good::Iron].times(rock.deposit[Good::Nickel]), 10);
        assert!(rock.deposit[Good::Water].is_zero());
    }

    #[test]
    fn newcomers_drift_into_the_region() {
        let mut dice = Dice::new(5);
        for id in 0..200 {
            let rock = Rock::entering(RockId(id), 0, &mut dice);
            let now = rock.position(0).distance(Point::CERES);
            let later = rock.position(10 * DAY).distance(Point::CERES);
            assert!(now < REGION_RADIUS && later <= now, "{rock:?}");
        }
    }
}
