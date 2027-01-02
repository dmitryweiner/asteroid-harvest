//! Сам мир: что в нём есть и как идёт время.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::ceres::Warehouse;
use crate::charts::Chart;
use crate::city::City;
use crate::dice::Dice;
use crate::goods::{Good, Node, Stock};
use crate::neighbours::{Debt, Neighbour};
use crate::news::Event;
use crate::pirates::Danger;
use crate::rocks::{Rock, RockId, RockKind};
use crate::ships::{Place, Ship, ShipId, ShipKind};
use crate::units::{HOUR, Mass, Point, Time};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProspectorId(pub u32);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prospector {
    pub id: ProspectorId,
    pub alive: bool,
    /// Деньги в кредитах.
    pub money: i64,
    /// Транспортный модуль, в котором старатель живёт.
    pub module: ShipId,
    /// Оплаченные заказы, которые ждут на Церере.
    pub warehouse: Warehouse,
    /// Каталог астероидов.
    pub charts: Vec<Chart>,
    /// Когда прилетит сосед, если его позвали.
    #[serde(default)]
    pub help_at: Option<Time>,
    /// Долг Церере за помощь.
    #[serde(default)]
    pub debt: i64,
    /// Что сдал на Цереру с последнего её отчёта.
    #[serde(default)]
    pub(crate) delivered: Stock,
    #[serde(default)]
    pub(crate) danger: Danger,
    /// За этого старателя играет компьютер.
    #[serde(default)]
    pub(crate) neighbour: Option<Neighbour>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct World {
    pub(crate) time: Time,
    pub(crate) dice: Dice,
    pub(crate) rocks: Vec<Rock>,
    pub(crate) prospectors: Vec<Prospector>,
    pub(crate) ships: Vec<Ship>,
    /// Новости, которые игра ещё не забрала.
    pub(crate) events: Vec<Event>,
    /// Случайность пиратов. Своя, чтобы остальной мир от них не менялся.
    #[serde(default)]
    pub(crate) pirate_dice: Option<Dice>,
    /// Церера живёт своей жизнью. `None` – пока никто не вдохнул жизнь в этот мир.
    #[serde(default)]
    pub(crate) city: Option<City>,
    /// Кто из старателей кому должен.
    #[serde(default)]
    pub(crate) debts: Vec<Debt>,
}

impl World {
    /// Новый мир с одним старателем.
    pub fn new(seed: u64) -> World {
        let mut world = World {
            time: 0,
            dice: Dice::new(seed),
            rocks: Vec::new(),
            prospectors: Vec::new(),
            ships: Vec::new(),
            events: Vec::new(),
            pirate_dice: None,
            city: None,
            debts: Vec::new(),
        };
        world.settle();
        while world.rocks.len() < ROCK_COUNT {
            let id = world.new_rock_id();
            let rock = Rock::scattered(id, 0, &mut world.dice);
            world.rocks.push(rock);
        }
        world.hand_out_charts(ProspectorId(0));
        for index in 0..world.ships.len() {
            world.note_rock(index);
        }
        world
    }

    /// Оживляет мир: город на Церере начинает жить, а рядом селятся соседи. У давно начатой партии это происходит при первом
    /// запуске новой версии, второй раз ничего не меняет.
    pub fn enliven(&mut self) {
        if self.city.is_none() {
            let seed = self.time as u64 ^ (self.rocks[0].id.0 as u64) << 20;
            self.city = Some(City::new(self.time, Dice::new(seed)));
        }
        if self.prospectors.len() == 1 {
            self.invite_neighbours();
        }
    }

    pub fn time(&self) -> Time {
        self.time
    }

    /// Проходит одна секунда.
    pub fn tick(&mut self) {
        self.time += 1;
        let new_hour = self.time % HOUR == 0;
        if new_hour {
            self.replace_gone_rocks();
            self.run_city();
        }
        for index in 0..self.ships.len() {
            self.run_power(index);
            self.run_ship(index);
            if new_hour {
                self.note_if_in_touch(index);
                self.note_rock(index);
                // Двигатель проверяют пробным пуском, перед самым вылетом.
                for node in [Node::Panels, Node::Drill, Node::Processor, Node::Transmitter] {
                    self.test_node(index, node);
                }
            }
        }
        for who in 0..self.prospectors.len() {
            self.receive_help(who);
            self.breathe(who);
            if new_hour {
                self.check_oxygen(who);
            }
            self.run_pirates(who);
            self.run_neighbour(who);
        }
    }

    /// Новый старатель на богатом углистом астероиде, рядом с которым есть железо-никелевый.
    pub(crate) fn settle(&mut self) {
        let home = self.random_point_around(Point::CERES, HOME_DISTANCE);
        self.settle_at(home);
    }

    /// То же в указанном месте.
    pub(crate) fn settle_at(&mut self, home: Point) -> ProspectorId {
        let id = ProspectorId(self.prospectors.len() as u32);
        let home_rock = self.add_rock(RockKind::RichCarbon, home);
        let metal = loop {
            let place = self.random_point_around(home, FIRST_METAL_DISTANCE);
            if place.distance(Point::CERES) > CLEAR_OF_CERES {
                break place;
            }
        };
        self.add_rock(RockKind::Metal, metal);
        let place = Place::Rock(home_rock);
        let module = self.add_ship(id, ShipKind::Module, String::new(), place);
        let stock = &mut self.ships[module].hold;
        stock[Good::Methane] = FIRST_PROPELLANT.part(1, PROPELLANT_PARTS);
        stock[Good::Oxygen] = FIRST_PROPELLANT - stock[Good::Methane]
            + Mass::micrograms(BREATH_PER_DAY.as_micrograms() * FIRST_BREATH_DAYS);
        for (good, mass) in PRINT_COST {
            stock[good] = mass.part(FIRST_PRINTS, 1);
        }
        self.prospectors.push(Prospector {
            id,
            alive: true,
            money: FIRST_MONEY,
            module: self.ships[module].id,
            warehouse: Warehouse::default(),
            charts: Vec::new(),
            help_at: None,
            debt: 0,
            delivered: Stock::default(),
            danger: Danger::for_newcomer(),
            neighbour: None,
        });
        // Первый комбайн зовут именно так. Если из букв сложилось слово, то это случайность.
        let name = if id.0 == 0 { "YOLO812".to_string() } else { self.new_name() };
        self.add_ship(id, ShipKind::Harvester, name, place);
        id
    }

    fn add_rock(&mut self, kind: RockKind, place: Point) -> RockId {
        let id = self.new_rock_id();
        let rock = Rock::new(id, kind, place, self.time, &mut self.dice);
        self.rocks.push(rock);
        id
    }

    fn new_rock_id(&mut self) -> RockId {
        loop {
            let id = RockId(self.dice.between(1000, 9999) as u32);
            if self.rock(id).is_none() {
                return id;
            }
        }
    }

    /// Случайная точка на расстоянии от `low` до `high` метров. Без тригонометрии, чтобы всё осталось целым.
    fn random_point_around(&mut self, center: Point, (low, high): (i64, i64)) -> Point {
        loop {
            let place = Point::new(
                center.x + self.dice.between(-high, high),
                center.y + self.dice.between(-high, high),
            );
            if (low..=high).contains(&place.distance(center)) {
                return place;
            }
        }
    }

    pub(crate) fn rock(&self, id: RockId) -> Option<&Rock> {
        self.rocks.iter().find(|rock| rock.id == id)
    }

    fn replace_gone_rocks(&mut self) {
        for index in 0..self.rocks.len() {
            let place = self.rocks[index].position(self.time);
            let occupied = Place::Rock(self.rocks[index].id);
            // Камень, у которого стоит корабль, остаётся в игре и за краем области.
            if place.distance(Point::CERES) > REGION_RADIUS
                && self.ships.iter().all(|ship| ship.bound() != occupied)
            {
                let id = self.new_rock_id();
                self.rocks[index] = Rock::entering(id, self.time, &mut self.dice);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::DAY;

    fn after(seed: u64, ticks: Time) -> World {
        let mut world = World::new(seed);
        for _ in 0..ticks {
            world.tick();
        }
        world
    }

    #[test]
    fn same_seed_gives_the_same_world() {
        assert_eq!(after(7, 40 * DAY), after(7, 40 * DAY));
        assert_ne!(after(7, DAY), after(8, DAY));
    }

    #[test]
    fn saved_world_continues_the_same_way() {
        let mut world = after(7, 20 * DAY);
        let text = serde_json::to_string(&world).unwrap();
        let mut loaded: World = serde_json::from_str(&text).unwrap();
        assert_eq!(world, loaded);
        for _ in 0..20 * DAY {
            world.tick();
            loaded.tick();
        }
        assert_eq!(world, loaded);
    }

    #[test]
    fn home_is_twelve_days_away_and_metal_is_near() {
        for seed in 0..50 {
            let world = World::new(seed);
            let home = &world.rocks[0];
            let ceres_km = home.position(0).distance(Point::CERES) / 1000;
            assert!((950_000..=1_050_000).contains(&ceres_km));
            assert_eq!(home.kind, RockKind::RichCarbon);
            let nearest_metal = world
                .rocks
                .iter()
                .filter(|rock| rock.kind == RockKind::Metal)
                .map(|rock| rock.position(0).distance(home.position(0)) / 1000)
                .min();
            assert!(nearest_metal.unwrap() <= 700_000);
        }
    }

    #[test]
    fn region_always_has_fifty_rocks_inside() {
        let world = after(3, 200 * DAY);
        assert_eq!(world.rocks.len(), ROCK_COUNT);
        for rock in &world.rocks {
            let place = rock.position(world.time);
            if world.ships.iter().any(|ship| ship.bound() == Place::Rock(rock.id)) {
                continue;
            }
            assert!(place.distance(Point::CERES) < REGION_RADIUS + 1_000_000);
        }
        assert_ne!(
            world.rocks.iter().map(|rock| rock.id).collect::<Vec<_>>(),
            World::new(3).rocks.iter().map(|rock| rock.id).collect::<Vec<_>>(),
            "за двести суток кто-нибудь должен уйти"
        );
    }
}
