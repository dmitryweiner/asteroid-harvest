//! Последнее, что старатель знает о своём корабле.

use serde::{Deserialize, Serialize};

use crate::goods::{Node, Parts, Stock};
use crate::orders::Task;
use crate::ships::{Location, Ship};
use crate::units::{Mass, Time};
use crate::world::World;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// Когда корабль в последний раз выходил на связь.
    pub time: Time,
    pub location: Location,
    pub propellant: Mass,
    pub hold: Stock,
    pub parts: Parts,
    pub battery: i64,
    pub task: Option<Task>,
    pub broken: Vec<Node>,
}

impl Report {
    pub(crate) fn of(ship: &Ship, time: Time) -> Report {
        Report {
            time,
            location: ship.location.clone(),
            propellant: ship.propellant,
            hold: ship.hold.clone(),
            parts: ship.parts.clone(),
            battery: ship.battery,
            task: ship.task.clone(),
            broken: Node::ALL.into_iter().filter(|node| ship.has_node(*node) && !ship.works(*node)).collect(),
        }
    }
}

impl World {
    /// Запоминает, каким старатель видит корабль сейчас.
    pub(crate) fn note(&mut self, index: usize) {
        self.ships[index].report = Some(Report::of(&self.ships[index], self.time));
    }

    pub(crate) fn note_if_in_touch(&mut self, index: usize) {
        if self.in_touch(index) {
            self.note(index);
        }
    }

    /// Что старатель знает о корабле: свежие данные, если есть связь, или последние известные.
    pub(crate) fn known(&self, index: usize) -> Report {
        let ship = &self.ships[index];
        match &ship.report {
            Some(report) if !self.in_touch(index) => report.clone(),
            _ => Report::of(ship, self.time),
        }
    }
}
