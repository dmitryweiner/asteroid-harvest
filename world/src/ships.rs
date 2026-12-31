//! Корабли: комбайны и транспортный модуль.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::base::Base;
use crate::charts::Search;
use crate::flight::{Drive, Leg};
use crate::goods::{Parts, Stock};
use crate::orders::Task;
use crate::reports::Report;
use crate::rocks::RockId;
use crate::units::{Mass, Point};
use crate::wear::Wear;
use crate::world::{ProspectorId, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShipId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShipKind {
    Harvester,
    /// Транспортный модуль: дом старателя, склад, переработчик и принтер.
    Module,
}

/// Где можно стоять.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Ceres,
    Rock(RockId),
    /// Просто пустота.
    Void(Point),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Location {
    At(Place),
    Flying(Leg),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ship {
    pub id: ShipId,
    pub owner: ProspectorId,
    pub kind: ShipKind,
    /// Хеш серийного номера. У модуля имени нет.
    pub name: String,
    pub location: Location,
    #[serde(default)]
    pub drive: Drive,
    /// Горючее в баках комбайна, а у ионного и термоядерного – вода. Модуль летает на том, что лежит у него на складе.
    pub propellant: Mass,
    /// Трюм комбайна или склад модуля.
    pub hold: Stock,
    pub parts: Parts,
    /// Заряд батареи, Дж.
    pub battery: i64,
    pub task: Option<Task>,
    /// Износ узлов, по порядку `Node::ALL`.
    pub nodes: [Wear; 5],
    /// Хозяйство, есть только у модуля.
    pub base: Option<Base>,
    /// Поиск астероида, который оказался не там, где его ждали.
    pub search: Option<Search>,
    /// Последний доклад, пока корабль был на связи.
    pub(crate) report: Option<Report>,
    /// Новый комбайн по прилёте представляется.
    pub(crate) stranger: bool,
}

impl Ship {
    pub(crate) fn new(id: ShipId, owner: ProspectorId, kind: ShipKind, name: String, place: Place) -> Ship {
        let mut ship = Ship {
            id,
            owner,
            kind,
            name,
            location: Location::At(place),
            drive: Drive::Methane,
            propellant: Mass::ZERO,
            hold: Stock::default(),
            parts: Parts::default(),
            battery: 0,
            task: None,
            nodes: Default::default(),
            base: (kind == ShipKind::Module).then(Base::default),
            search: None,
            report: None,
            stranger: false,
        };
        ship.battery = ship.battery_capacity();
        ship
    }

    pub fn place(&self) -> Option<Place> {
        match &self.location {
            Location::At(place) => Some(*place),
            Location::Flying(_) => None,
        }
    }

    /// Где корабль стоит или куда летит.
    pub(crate) fn bound(&self) -> Place {
        if let Some(search) = &self.search {
            return Place::Rock(search.rock);
        }
        match &self.location {
            Location::At(place) => *place,
            Location::Flying(leg) => leg.bound,
        }
    }

    pub fn dry_mass(&self) -> Mass {
        let hull = match self.kind {
            ShipKind::Harvester => HARVESTER_DRY,
            ShipKind::Module => MODULE_DRY,
        };
        hull + engine_mass(self.drive)
    }

    pub fn cargo_mass(&self) -> Mass {
        self.hold.total() + self.parts.mass()
    }

    pub fn mass(&self) -> Mass {
        self.dry_mass() + self.cargo_mass() + self.propellant
    }

    /// Сколько ещё поместится в трюм. Склад модуля не ограничен.
    pub fn room(&self) -> Mass {
        match self.kind {
            ShipKind::Harvester => (HARVESTER_HOLD - self.cargo_mass()).or_zero(),
            ShipKind::Module => Mass::tons(1_000_000),
        }
    }

    pub fn battery_capacity(&self) -> i64 {
        match self.kind {
            ShipKind::Harvester => HARVESTER_BATTERY,
            ShipKind::Module => MODULE_BATTERY,
        }
    }

    pub fn has_power(&self) -> bool {
        self.battery > 0
    }
}

impl World {
    pub(crate) fn ship_index(&self, id: ShipId) -> Option<usize> {
        self.ships.iter().position(|ship| ship.id == id)
    }

    pub(crate) fn module_index(&self, owner: ProspectorId) -> usize {
        self.ship_index(self.prospectors[owner.0 as usize].module).expect("модуль есть у каждого старателя")
    }

    /// Стоит ли корабль рядом с модулем хозяина.
    pub(crate) fn is_home(&self, index: usize) -> bool {
        let home = &self.ships[self.module_index(self.ships[index].owner)];
        home.place().is_some() && home.place() == self.ships[index].place()
    }

    pub(crate) fn place_position(&self, place: Place) -> Point {
        match place {
            Place::Ceres => Point::CERES,
            Place::Void(point) => point,
            Place::Rock(id) => {
                self.rock(id).expect("камень, у которого стоит корабль, не пропадает").position(self.time)
            }
        }
    }

    pub(crate) fn ship_position(&self, index: usize) -> Point {
        match &self.ships[index].location {
            Location::At(place) => self.place_position(*place),
            Location::Flying(leg) => leg.position(self.time),
        }
    }

    pub(crate) fn add_ship(
        &mut self,
        owner: ProspectorId,
        kind: ShipKind,
        name: String,
        place: Place,
    ) -> usize {
        // Угнанные из списка пропадают, поэтому длина списка не годится.
        let id = ShipId(self.ships.iter().map(|ship| ship.id.0 + 1).max().unwrap_or(0));
        self.ships.push(Ship::new(id, owner, kind, name, place));
        self.ships.len() - 1
    }

    /// Имя комбайна: 3–4 латинские буквы и три цифры.
    pub(crate) fn new_name(&mut self) -> String {
        loop {
            let letters = self.dice.between(3, 4);
            let mut name: String =
                (0..letters).map(|_| (b'A' + self.dice.between(0, 25) as u8) as char).collect();
            name += &format!("{:03}", self.dice.between(0, 999));
            if self.ships.iter().all(|ship| ship.name != name) {
                return name;
            }
        }
    }
}
