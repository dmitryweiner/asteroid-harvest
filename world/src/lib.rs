//! Мир игры: правила, время, команды. Ничего не знает об экране, клавиатуре, файлах и часах.
//!
//! Мир меняется только через такт ([`World::tick`], одна секунда) и через команду старателя.
//! Одинаковые начальное число и команды дают одинаковый мир.

pub mod balance;
mod base;
mod brain;
mod ceres;
mod charts;
mod city;
mod command;
mod dice;
mod flight;
mod goods;
mod neighbours;
mod news;
mod orders;
mod pirates;
mod power;
mod reports;
mod rocks;
mod ships;
mod sos;
mod transfer;
mod turn;
mod units;
mod view;
mod wear;
mod world;

pub use base::{
    Base, Printing, Processor, after_processing, breath_days, fuel_from_raw, fuel_per_day, raw_for_fuel,
};
pub use ceres::{Purchase, Warehouse, fuel_cents, propellant_cents};
pub use charts::{Body, Chart, Look, Search, Watch};
pub use city::{CityNews, Promo};
pub use command::{Command, Refusal};
pub use flight::{Brake, Drive, Flight, Leg, flight, travel_time};
pub use goods::{Good, Node, Parts, Stock};
pub use neighbours::{Aid, Debt, Gossip, NeighbourView, Request};
pub use news::{Event, Failure, News};
pub use orders::{
    BALLAST, Depot, Destination, Estimate, Order, Task, ballast_to_throw, fuel_in, fuel_to_add, propellant_in,
};
pub use pirates::{Defence, Guard, RaidPhase, RaidView, Threat};
pub use reports::Report;
pub use rocks::{Rock, RockId, RockKind};
pub use ships::{Location, Place, Ship, ShipId, ShipKind, Spare, Upgrade, Upgrades};
pub use turn::TurnBack;
pub use units::{DAY, HOUR, MINUTE, Mass, Point, Time};
pub use view::{Echo, EchoKind, RockView, ShipView, View};
pub use wear::Wear;
pub use world::{Prospector, ProspectorId, World};

#[cfg(test)]
mod scenarios;
