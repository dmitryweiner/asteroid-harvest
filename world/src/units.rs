//! Величины мира. Всё целое, чтобы мир получался одинаковым на любой машине.

use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

use serde::{Deserialize, Serialize};

/// Время мира в секундах от начала игры.
pub type Time = i64;

pub const MINUTE: Time = 60;
pub const HOUR: Time = 60 * MINUTE;
pub const DAY: Time = 24 * HOUR;

/// Масса в микрограммах: старатель вдыхает меньше 10 мг кислорода в секунду, и это тоже надо считать.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Mass(i64);

impl Mass {
    pub const ZERO: Mass = Mass(0);

    pub const fn micrograms(value: i64) -> Mass {
        Mass(value)
    }

    pub const fn as_micrograms(self) -> i64 {
        self.0
    }

    pub const fn grams(value: i64) -> Mass {
        Mass(value * 1_000_000)
    }

    pub const fn kg(value: i64) -> Mass {
        Mass(value * 1_000_000_000)
    }

    pub const fn tons(value: i64) -> Mass {
        Mass::kg(value * 1000)
    }

    /// Целые килограммы, дробная часть отбрасывается.
    pub const fn whole_kg(self) -> i64 {
        self.0 / 1_000_000_000
    }

    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn or_zero(self) -> Mass {
        self.max(Mass::ZERO)
    }

    /// Доля массы `num / den`.
    pub const fn part(self, num: i64, den: i64) -> Mass {
        Mass((self.0 as i128 * num as i128 / den as i128) as i64)
    }

    /// Сколько раз `other` помещается в этой массе.
    pub const fn times(self, other: Mass) -> i64 {
        self.0 / other.0
    }

    /// Столько приходится на одну секунду, если за сутки набирается `self`.
    pub const fn per_second_of_day(self) -> Mass {
        Mass(self.0 / DAY)
    }
}

impl Add for Mass {
    type Output = Mass;
    fn add(self, other: Mass) -> Mass {
        Mass(self.0 + other.0)
    }
}

impl Sub for Mass {
    type Output = Mass;
    fn sub(self, other: Mass) -> Mass {
        Mass(self.0 - other.0)
    }
}

impl Neg for Mass {
    type Output = Mass;
    fn neg(self) -> Mass {
        Mass(-self.0)
    }
}

impl AddAssign for Mass {
    fn add_assign(&mut self, other: Mass) {
        self.0 += other.0;
    }
}

impl SubAssign for Mass {
    fn sub_assign(&mut self, other: Mass) {
        self.0 -= other.0;
    }
}

impl Sum for Mass {
    fn sum<I: Iterator<Item = Mass>>(items: I) -> Mass {
        items.fold(Mass::ZERO, Add::add)
    }
}

/// Место на карте в метрах от Цереры. `x` – вдоль орбиты по ходу движения, `y` – от Солнца.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

impl Point {
    pub const CERES: Point = Point { x: 0, y: 0 };

    pub const fn new(x: i64, y: i64) -> Point {
        Point { x, y }
    }

    pub const fn km(x: i64, y: i64) -> Point {
        Point::new(x * 1000, y * 1000)
    }

    pub fn distance(self, other: Point) -> i64 {
        let (dx, dy) = ((self.x - other.x) as i128, (self.y - other.y) as i128);
        (dx * dx + dy * dy).isqrt() as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_survives_the_whole_region() {
        assert_eq!(Point::km(3, 0).distance(Point::km(0, 4)), 5000);
        let far = Point::km(-3_000_000, 0).distance(Point::km(3_000_000, 0));
        assert_eq!(far, 6_000_000_000);
    }

    #[test]
    fn part_of_a_big_mass_does_not_overflow() {
        assert_eq!(Mass::tons(1000).part(717, 1000), Mass::tons(717));
    }
}
