//! Что видит старатель. Экран читает только это: сам мир ему не показывают.

use crate::balance::{CRUISE_SPEED, RADAR_RANGE};
use crate::base::{Base, breath_days};
use crate::ceres::Warehouse;
use crate::charts::Chart;
use crate::city::{Promo, sell_cents};
use crate::flight::Drive;
use crate::goods::Good;
use crate::neighbours::NeighbourView;
use crate::pirates::RaidView;
use crate::reports::Report;
use crate::rocks::RockId;
use crate::ships::{Location, Place, ShipId, ShipKind, Spare, Upgrades};
use crate::units::{Mass, Point, Time};
use crate::world::{ProspectorId, World};

#[derive(Clone, Debug)]
pub struct View {
    pub time: Time,
    pub alive: bool,
    /// Погиб от рук пиратов, а не задохнулся.
    pub killed: bool,
    /// Нападение, о котором старатель знает.
    pub raid: Option<RaidView>,
    pub money: i64,
    pub debt: i64,
    /// Когда прилетит сосед, если его позвали.
    pub help_at: Option<Time>,
    /// Есть ли у старателя связь.
    pub radio: bool,
    /// На сколько суток хватит кислорода.
    pub breath_days: i64,
    pub warehouse: Warehouse,
    /// На что Церера подняла цену.
    pub promo: Option<Promo>,
    pub base: Base,
    pub rocks: Vec<RockView>,
    /// Первым идёт модуль.
    pub ships: Vec<ShipView>,
    pub neighbours: Vec<NeighbourView>,
    /// Всё, что сейчас видит радар модуля, ближние первыми.
    pub radar: Vec<Echo>,
}

/// Отметка на радаре. Радар видит то, что есть на самом деле, и молчащие корабли тоже.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Echo {
    pub what: EchoKind,
    pub place: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EchoKind {
    Rock(RockId),
    Ship(ShipId),
    /// Сосед, который летит на сигнал бедствия.
    Neighbour,
    /// Корабль другого старателя.
    Guest(ProspectorId),
    /// Корабль без позывных.
    Stranger,
}

#[derive(Clone, Debug)]
pub struct RockView {
    pub chart: Chart,
    /// Где камень должен быть сейчас и насколько может оказаться в стороне, м.
    pub place: Point,
    pub radius: i64,
}

#[derive(Clone, Debug)]
pub struct ShipView {
    pub id: ShipId,
    pub kind: ShipKind,
    pub name: String,
    pub drive: Drive,
    /// Второй двигатель, если он есть.
    pub spare: Option<Spare>,
    pub upgrades: Upgrades,
    pub in_touch: bool,
    /// Стоит рядом с модулем.
    pub home: bool,
    /// Столько груза надо выбросить, чтобы хватило горючего на перелёт. `None` – не надо или без толку.
    pub excess: Option<Mass>,
    /// Горючего не хватит, даже если выбросить весь груз.
    pub stranded: bool,
    /// Последнее, что известно. Если связь есть, то это «сейчас».
    pub report: Report,
    pub place: Point,
}

impl View {
    pub fn module(&self) -> &ShipView {
        &self.ships[0]
    }

    pub fn ship(&self, id: ShipId) -> Option<&ShipView> {
        self.ships.iter().find(|ship| ship.id == id)
    }

    /// Почём Церера берёт килограмм, в сотых долях кредита.
    pub fn sell_cents(&self, good: Good) -> i64 {
        sell_cents(self.promo, good)
    }

    pub fn neighbour(&self, id: ProspectorId) -> Option<&NeighbourView> {
        self.neighbours.iter().find(|one| one.id == id)
    }

    pub fn rock(&self, id: RockId) -> Option<&RockView> {
        self.rocks.iter().find(|rock| rock.chart.rock == id)
    }

    pub fn harvesters(&self) -> impl Iterator<Item = &ShipView> {
        self.ships.iter().filter(|ship| ship.kind == ShipKind::Harvester)
    }
}

impl World {
    pub fn view(&self, owner: ProspectorId) -> View {
        let who = &self.prospectors[owner.0 as usize];
        let home = &self.ships[self.module_index(owner)];
        let rocks = who.charts.iter().map(|chart| {
            let chart = self.current_chart(owner, chart);
            RockView { place: chart.expected(self.time), radius: chart.radius(self.time), chart }
        });
        let rocks: Vec<RockView> = rocks.collect();
        let ships = (0..self.ships.len()).filter(|index| self.ships[*index].owner == owner).map(|index| {
            let ship = &self.ships[index];
            let report = self.known(index);
            let place = match &report.location {
                // Из той же записи, что и сам камень, чтобы они не разъехались даже на метр.
                Location::At(Place::Rock(id)) => {
                    rocks.iter().find(|rock| rock.chart.rock == *id).map_or_else(
                        || self.expected_position(owner, Place::Rock(*id), self.time),
                        |rock| rock.place,
                    )
                }
                Location::At(place) => self.place_position(*place),
                Location::Flying(leg) => leg.position(self.time),
            };
            ShipView {
                id: ship.id,
                kind: ship.kind,
                name: ship.name.clone(),
                drive: ship.drive,
                spare: ship.spare.clone(),
                upgrades: ship.upgrades,
                in_touch: self.in_touch(index),
                home: self.is_home(index),
                excess: self.excess_cargo(index).filter(|_| self.in_touch(index)),
                stranded: self.in_touch(index) && !self.aid_for(index).is_zero(),
                report,
                place,
            }
        });
        let mut ships: Vec<ShipView> = ships.collect();
        ships.sort_by_key(|ship| (ship.kind != ShipKind::Module, ship.id.0));
        View {
            time: self.time,
            alive: who.alive,
            killed: who.danger.killed,
            raid: self.raid_view(owner),
            money: who.money,
            debt: who.debt,
            help_at: who.help_at,
            radio: self.has_radio(owner),
            breath_days: breath_days(home.hold[Good::Oxygen]),
            warehouse: who.warehouse.clone(),
            promo: self.promo().filter(|_| self.has_radio(owner)),
            base: home.base.clone().expect("у модуля есть хозяйство"),
            rocks,
            ships,
            neighbours: self.neighbour_views(owner),
            radar: self.radar(owner),
        }
    }

    fn radar(&self, owner: ProspectorId) -> Vec<Echo> {
        let home = self.module_index(owner);
        if !self.ships[home].has_power() {
            return Vec::new();
        }
        let here = self.ship_position(home);
        let rocks = self.rocks.iter().map(|rock| (EchoKind::Rock(rock.id), rock.position(self.time)));
        let ships = (0..self.ships.len()).filter(|index| *index != home).map(|index| {
            let ship = &self.ships[index];
            let what =
                if ship.owner == owner { EchoKind::Ship(ship.id) } else { EchoKind::Guest(ship.owner) };
            (what, self.ship_position(index))
        });
        // Сосед летит со стороны Цереры с обычной скоростью.
        let neighbour = self.prospectors[owner.0 as usize].help_at.map(|arrive| {
            let away = (arrive - self.time).max(0) * CRUISE_SPEED;
            let whole = here.distance(Point::CERES).max(1);
            let along = |a: i64| a - (a as i128 * away as i128 / whole as i128) as i64;
            (EchoKind::Neighbour, Point::new(along(here.x), along(here.y)))
        });
        let mut echoes: Vec<Echo> = rocks
            .chain(ships)
            .chain(neighbour)
            .chain(self.raider_on_radar(owner).map(|place| (EchoKind::Stranger, place)))
            .filter(|(_, place)| place.distance(here) <= RADAR_RANGE)
            .map(|(what, place)| Echo { what, place })
            .collect();
        echoes.sort_by_key(|echo| echo.place.distance(here));
        echoes
    }
}
