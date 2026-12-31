//! Торговля с Церерой.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::command::Refusal;
use crate::goods::{Good, Node, Parts, Stock};
use crate::news::News;
use crate::orders::{Destination, Order, Task};
use crate::ships::{Place, ShipKind};
use crate::units::Mass;
use crate::world::{ProspectorId, World};

/// Что можно заказать на Церере по радио.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purchase {
    Good(Good, Mass),
    Part(Node),
    Harvester,
}

impl Purchase {
    /// `None` – такого не продают.
    pub fn cost(self) -> Option<i64> {
        match self {
            Purchase::Good(good, mass) => price(good).buy.map(|cents| cost_of(mass, cents)),
            Purchase::Part(_) => Some(PART_PRICE),
            Purchase::Harvester => Some(HARVESTER_PRICE),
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
            Purchase::Harvester => self.launch_new_harvester(owner),
        }
        self.tell(owner, News::Bought { what, money: cost });
        Ok(())
    }

    /// Новый комбайн летит к хозяину сам, горючее на дорогу входит в цену.
    fn launch_new_harvester(&mut self, owner: ProspectorId) {
        let name = self.new_name();
        let index = self.add_ship(owner, ShipKind::Harvester, name, Place::Ceres);
        let order = Order::Fly { to: Destination::Home };
        self.ships[index].propellant = NEW_HARVESTER_PROPELLANT
            + crate::flight::burn_to_arrive_with(HARVESTER_DRY + NEW_HARVESTER_PROPELLANT);
        self.ships[index].stranger = true;
        self.ships[index].task = Some(Task::new(order, false));
    }

    /// Продаёт со склада или из трюма корабля, который стоит на Церере.
    pub(crate) fn sell(&mut self, index: usize, good: Good, wanted: Mass) {
        let mass = self.ships[index].hold.take(good, wanted);
        if mass.is_zero() {
            return;
        }
        let money = cost_of(mass, price(good).sell);
        let owner = self.ships[index].owner;
        let who = &mut self.prospectors[owner.0 as usize];
        let held = who.debt.min(money / DEBT_SHARE);
        let money = money - held;
        who.debt -= held;
        who.money += money;
        who.danger.hear_of_sale(money + held);
        // Квитанцию присылает Церера, поэтому она приходит, даже если сам корабль молчит.
        self.tell_by_radio(owner, News::Sold { ship: self.ships[index].id, good, mass, money, held });
    }

    /// Заправляет модуль у причала: метан и кислород сразу попадают на склад.
    pub(crate) fn fuel_up(&mut self, owner: ProspectorId, home: usize, mass: Mass) -> Result<(), Refusal> {
        let paid = cost_of(mass, propellant_cents());
        let who = &mut self.prospectors[owner.0 as usize];
        if paid > who.money {
            return Err(Refusal::NoMoney);
        }
        who.money -= paid;
        let methane = mass.part(1, PROPELLANT_PARTS);
        let ship = &mut self.ships[home];
        ship.hold[Good::Methane] += methane;
        ship.hold[Good::Oxygen] += mass - methane;
        self.tell(owner, News::Refueled { ship: self.ships[home].id, mass, paid });
        Ok(())
    }

    /// Грузит оплаченное, сколько поместится. Возвращает, взяли ли хоть что-нибудь.
    pub(crate) fn load_purchases(&mut self, index: usize) -> bool {
        let ship = &mut self.ships[index];
        let warehouse = &mut self.prospectors[ship.owner.0 as usize].warehouse;
        let before = ship.cargo_mass();
        for node in Node::ALL {
            while ship.room() >= PART_MASS && warehouse.parts.take(node) {
                ship.parts.add(node);
            }
        }
        for good in Good::ALL {
            let room = ship.room();
            ship.hold[good] += warehouse.goods.take(good, room);
        }
        ship.cargo_mass() > before
    }
}
