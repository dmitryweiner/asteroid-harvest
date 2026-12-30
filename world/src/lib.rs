//! Мир игры: правила, время, команды. Ничего не знает об экране, клавиатуре, файлах и часах.
//!
//! Мир меняется только через такт ([`World::tick`], одна секунда) и через команду старателя.
//! Одинаковые начальное число и команды дают одинаковый мир.

pub mod balance;
mod dice;
mod goods;
mod rocks;
mod units;
mod world;

pub use goods::{Good, Stock};
pub use rocks::{Rock, RockId, RockKind};
pub use units::{DAY, HOUR, MINUTE, Mass, Point, Time};
pub use world::{Prospector, ProspectorId, World};
