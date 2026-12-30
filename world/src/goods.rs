//! Всё, что можно добыть, сделать, перевезти и продать.

use std::ops::{Index, IndexMut};

use serde::{Deserialize, Serialize};

use crate::units::Mass;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Good {
    Iron,
    Nickel,
    Hydrocarbons,
    Water,
    Methane,
    Oxygen,
}

impl Good {
    pub const ALL: [Good; 6] =
        [Good::Iron, Good::Nickel, Good::Hydrocarbons, Good::Water, Good::Methane, Good::Oxygen];

    /// То, что лежит в астероидах. Остальное делают сами.
    pub const RAW: [Good; 4] = [Good::Iron, Good::Nickel, Good::Hydrocarbons, Good::Water];
}

/// Запас: сколько чего есть.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stock([Mass; 6]);

impl Stock {
    pub fn total(&self) -> Mass {
        self.0.iter().copied().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.total().is_zero()
    }

    /// Забирает не больше `wanted` и возвращает, сколько получилось.
    pub fn take(&mut self, good: Good, wanted: Mass) -> Mass {
        let taken = wanted.min(self[good]);
        self[good] -= taken;
        taken
    }

    pub fn add_all(&mut self, other: Stock) {
        for good in Good::ALL {
            self[good] += other[good];
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Good, Mass)> + '_ {
        Good::ALL.into_iter().map(|good| (good, self[good])).filter(|(_, mass)| !mass.is_zero())
    }
}

impl Index<Good> for Stock {
    type Output = Mass;
    fn index(&self, good: Good) -> &Mass {
        &self.0[good as usize]
    }
}

impl IndexMut<Good> for Stock {
    fn index_mut(&mut self, good: Good) -> &mut Mass {
        &mut self.0[good as usize]
    }
}
