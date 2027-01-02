//! Торговля с Церерой.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::city::sell_cents;
use crate::command::Refusal;
use crate::flight::Drive;
use crate::goods::{Good, Node, Parts, Stock};
use crate::news::News;
use crate::orders::{Destination, Order, Task, pour_back};
use crate::ships::{Place, ShipKind, Spare, Upgrade};
use crate::units::Mass;
use crate::wear::Wear;
use crate::world::{ProspectorId, World};

/// Что можно заказать на Церере по радио.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purchase {
    Good(Good, Mass),
    Part(Node),
    Harvester,
    /// Новый комбайн сразу с ионным двигателем.
    IonHarvester,
}

impl Purchase {
    /// `None` – такого не продают.
    pub fn cost(self) -> Option<i64> {
        match self {
            Purchase::Good(good, mass) => price(good).buy.map(|cents| cost_of(mass, cents)),
            Purchase::Part(_) => Some(PART_PRICE),
            Purchase::Harvester => Some(HARVESTER_PRICE),
            Purchase::IonHarvester => Some(HARVESTER_PRICE + engine_price(Drive::Ion)),
        }
    }
}

/// Оплаченное, что лежит на Церере и ждёт, пока его заберут.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Warehouse {
    pub goods: Stock,
    pub parts: Parts,
}

impl Warehouse {
    pub fn is_empty(&self) -> bool {
        self.goods.is_empty() && self.parts.total() == 0
    }

    pub fn mass(&self) -> Mass {
        self.goods.total() + self.parts.mass()
    }

    /// Что из выбранного здесь действительно лежит.
    pub fn common(&self, pick: &Warehouse) -> Warehouse {
        let mut found = Warehouse::default();
        for good in Good::ALL {
            found.goods[good] = self.goods[good].min(pick.goods[good]);
        }
        for node in Node::ALL {
            for _ in 0..self.parts.count(node).min(pick.parts.count(node)) {
                found.parts.add(node);
            }
        }
        found
    }
}

/// Стоимость в кредитах при цене `cents` сотых за килограмм.
pub(crate) fn cost_of(mass: Mass, cents: i64) -> i64 {
    (mass.as_micrograms() as i128 * cents as i128 / Mass::kg(100).as_micrograms() as i128) as i64
}

/// Цена килограмма готового горючего: часть метана на четыре части кислорода.
pub fn propellant_cents() -> i64 {
    let cents = |good| price(good).buy.expect("горючее на Церере продают");
    (cents(Good::Methane) + (PROPELLANT_PARTS - 1) * cents(Good::Oxygen)) / PROPELLANT_PARTS
}

/// Цена килограмма того, на чём летает такой двигатель.
pub fn fuel_cents(drive: Drive) -> i64 {
    if drive.burns_water() {
        price(Good::Water).buy.expect("воду на Церере продают")
    } else {
        propellant_cents()
    }
}

impl World {
    pub(crate) fn buy(&mut self, owner: ProspectorId, what: Purchase) -> Result<(), Refusal> {
        let cost = what.cost().ok_or(Refusal::NotForSale)?;
        if !self.has_radio(owner) {
            return Err(Refusal::NoRadio);
        }
        let who = &mut self.prospectors[owner.0 as usize];
        if cost > who.money {
            return Err(Refusal::NoMoney);
        }
        who.money -= cost;
        match what {
            Purchase::Good(good, mass) => who.warehouse.goods[good] += mass,
            Purchase::Part(node) => who.warehouse.parts.add(node),
            Purchase::Harvester => self.launch_new_harvester(owner, Drive::Methane),
            Purchase::IonHarvester => self.launch_new_harvester(owner, Drive::Ion),
        }
        self.tell(owner, News::Bought { what, money: cost });
        Ok(())
    }

    /// Новый комбайн летит к хозяину сам, горючее на дорогу входит в цену.
    fn launch_new_harvester(&mut self, owner: ProspectorId, drive: Drive) {
        let name = self.new_name();
        let index = self.add_ship(owner, ShipKind::Harvester, name, Place::Ceres);
        let order = Order::Fly { to: Destination::Home };
        self.ships[index].drive = drive;
        self.ships[index].propellant = if drive.burns_water() {
            NEW_HARVESTER_WATER + self.water_home(index, NEW_HARVESTER_WATER)
        } else {
            NEW_HARVESTER_PROPELLANT
                + crate::flight::burn_to_arrive_with(HARVESTER_DRY + NEW_HARVESTER_PROPELLANT)
        };
        self.ships[index].stranger = true;
        self.ships[index].task = Some(Task::new(order, false));
    }

    /// Меняет двигатель у причала Цереры. Старый остаётся там, а слитое из баков Церера покупает.
    pub(crate) fn refit(&mut self, index: usize, drive: Drive) -> Result<(), Refusal> {
        let ship = &self.ships[index];
        let owner = ship.owner;
        if ship.place() != Some(Place::Ceres) || !self.in_touch(index) {
            return Err(Refusal::NotOnCeres);
        }
        if ship.has_drive(drive) {
            return Err(Refusal::Nothing);
        }
        let paid = engine_price(drive);
        let refund = if ship.drive.burns_water() == drive.burns_water() {
            0
        } else if drive.burns_water() {
            let methane = ship.propellant.part(1, PROPELLANT_PARTS);
            cost_of(methane, price(Good::Methane).sell)
                + cost_of(ship.propellant - methane, price(Good::Oxygen).sell)
        } else {
            cost_of(ship.propellant, price(Good::Water).sell)
        };
        let who = &mut self.prospectors[owner.0 as usize];
        if paid > who.money + refund {
            return Err(Refusal::NoMoney);
        }
        who.money += refund - paid;
        if drive == Drive::Fusion {
            who.danger.hear_of_fusion();
        }
        let ship = &mut self.ships[index];
        if ship.drive.burns_water() != drive.burns_water() {
            ship.propellant = Mass::ZERO;
        }
        ship.drive = drive;
        if !drive.burns_water() {
            // Метановому не подходит вода, поэтому второй снимают тоже.
            ship.spare = None;
        }
        ship.repair(Node::Engine);
        let id = ship.id;
        self.tell(owner, News::Refitted { ship: id, drive, paid, refund });
        self.note(index);
        Ok(())
    }

    /// Ставит второй двигатель к первому. Оба должны работать на воде: баки у них общие.
    pub(crate) fn add_engine(&mut self, index: usize, drive: Drive) -> Result<(), Refusal> {
        let ship = &self.ships[index];
        let owner = ship.owner;
        if ship.place() != Some(Place::Ceres) || !self.in_touch(index) {
            return Err(Refusal::NotOnCeres);
        }
        if ship.has_drive(drive) || ship.spare.is_some() {
            return Err(Refusal::Nothing);
        }
        if !ship.drive.burns_water() || !drive.burns_water() {
            return Err(Refusal::WrongFuel);
        }
        let paid = engine_price(drive);
        let who = &mut self.prospectors[owner.0 as usize];
        if paid > who.money {
            return Err(Refusal::NoMoney);
        }
        who.money -= paid;
        if drive == Drive::Fusion {
            who.danger.hear_of_fusion();
        }
        let ship = &mut self.ships[index];
        ship.spare = Some(Spare { drive, wear: Wear::default() });
        ship.use_drive(drive);
        let id = ship.id;
        self.tell(owner, News::EngineAdded { ship: id, drive, paid });
        self.note(index);
        Ok(())
    }

    /// Дополняет комбайн у причала.
    pub(crate) fn upgrade(&mut self, index: usize, what: Upgrade) -> Result<(), Refusal> {
        let ship = &self.ships[index];
        let owner = ship.owner;
        if ship.kind != ShipKind::Harvester {
            return Err(Refusal::WrongShip);
        }
        if ship.place() != Some(Place::Ceres) || !self.in_touch(index) {
            return Err(Refusal::NotOnCeres);
        }
        if ship.upgrades.has(what) {
            return Err(Refusal::Nothing);
        }
        let paid = upgrade_price(what);
        let who = &mut self.prospectors[owner.0 as usize];
        if paid > who.money {
            return Err(Refusal::NoMoney);
        }
        who.money -= paid;
        let ship = &mut self.ships[index];
        match what {
            Upgrade::Hold => ship.upgrades.hold = true,
            Upgrade::Tank => ship.upgrades.tank = true,
        }
        let id = ship.id;
        self.tell(owner, News::Upgraded { ship: id, what, paid });
        self.note(index);
        Ok(())
    }

    /// Продаёт со склада или из трюма корабля, который стоит на Церере.
    pub(crate) fn sell(&mut self, index: usize, good: Good, wanted: Mass) {
        let mass = self.ships[index].hold.take(good, wanted);
        if mass.is_zero() {
            return;
        }
        let money = cost_of(mass, sell_cents(self.promo(), good));
        let owner = self.ships[index].owner;
        if let Some(city) = &mut self.city {
            city.accept(good, mass);
        }
        let who = &mut self.prospectors[owner.0 as usize];
        let held = who.debt.min(money / DEBT_SHARE);
        let money = money - held;
        who.debt -= held;
        who.delivered[good] += mass;
        who.money += money;
        who.danger.hear_of_sale(money + held);
        // Квитанцию присылает Церера, поэтому она приходит, даже если сам корабль молчит.
        self.tell_by_radio(owner, News::Sold { ship: self.ships[index].id, good, mass, money, held });
    }

    /// Заправляет модуль у причала тем, на чём он летает. Всё сразу попадает на склад.
    pub(crate) fn fuel_up(&mut self, owner: ProspectorId, home: usize, mass: Mass) -> Result<(), Refusal> {
        let drive = self.ships[home].drive;
        let paid = cost_of(mass, fuel_cents(drive));
        let who = &mut self.prospectors[owner.0 as usize];
        if paid > who.money {
            return Err(Refusal::NoMoney);
        }
        who.money -= paid;
        pour_back(drive, &mut self.ships[home].hold, mass);
        self.tell(owner, News::Refueled { ship: self.ships[home].id, mass, paid });
        Ok(())
    }

    /// Грузит оплаченное, сколько поместится, а с `pick` – только выбранное. Возвращает, взяли ли хоть что-нибудь.
    pub(crate) fn load_purchases(&mut self, index: usize, pick: Option<&Warehouse>) -> bool {
        let ship = &mut self.ships[index];
        let warehouse = &mut self.prospectors[ship.owner.0 as usize].warehouse;
        let mut wanted = pick.map_or_else(|| warehouse.clone(), |pick| warehouse.common(pick));
        let before = ship.cargo_mass();
        for node in Node::ALL {
            while ship.room() >= PART_MASS && wanted.parts.take(node) && warehouse.parts.take(node) {
                ship.parts.add(node);
            }
        }
        for good in Good::ALL {
            let room = ship.room().min(wanted.goods[good]);
            ship.hold[good] += warehouse.goods.take(good, room);
        }
        ship.cargo_mass() > before
    }
}
