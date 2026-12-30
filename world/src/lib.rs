//! Мир игры: правила, время, команды. Ничего не знает об экране, клавиатуре, файлах и часах.
//!
//! Мир меняется только через такт ([`World::tick`], одна секунда) и через команду старателя.
//! Одинаковые начальное число и команды дают одинаковый мир.

pub mod balance;
mod ceres;
mod command;
mod dice;
mod flight;
mod goods;
mod news;
mod orders;
mod power;
mod rocks;
mod ships;
mod units;
mod world;

pub use ceres::Purchase;
pub use command::{Command, Refusal};
pub use flight::{Leg, travel_time};
pub use goods::{Good, Node, Parts, Stock};
pub use news::{Event, Failure, News};
pub use orders::{Depot, Destination, Estimate, Order, Task};
pub use rocks::{Rock, RockId, RockKind};
pub use ships::{Location, Place, Ship, ShipId, ShipKind};
pub use units::{DAY, HOUR, MINUTE, Mass, Point, Time};
pub use world::{Prospector, ProspectorId, World};

#[cfg(test)]
mod scenarios;
