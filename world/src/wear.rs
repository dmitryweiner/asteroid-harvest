//! Износ, поломки, починка и помощь застрявшим.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::command::Refusal;
use crate::dice::BILLION;
use crate::flight::Drive;
use crate::goods::Node;
use crate::news::News;
use crate::ships::{Ship, ShipId, ShipKind};
use crate::units::{DAY, HOUR, Mass, Time};
use crate::world::World;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Wear {
    pub broken: bool,
    /// Сколько секунд узел проработал после починки.
    pub worked: Time,
    /// До какого износа судьба узла уже решена.
    checked: Time,
}

impl Wear {
    /// Вероятность сломаться с прошлой проверки, в миллиардных долях.
    fn risk(&self, node: Node, drive: Drive) -> i64 {
        let life = (node_life(node, drive) * DAY / HOUR) as i128;
        let square = |time: Time| (time as i128).pow(2);
        let risk =
            (square(self.worked) - square(self.checked)) * BILLION as i128 / (life * life * square(HOUR));
        // Для больших промежутков точная формула – 1 - exp(-risk), но они короче срока службы.
        risk.min(BILLION as i128) as i64
    }
}

impl Ship {
    pub fn has_node(&self, node: Node) -> bool {
        match node {
            Node::Drill => self.kind == ShipKind::Harvester,
            Node::Processor => self.kind == ShipKind::Module,
            _ => true,
        }
    }

    pub fn works(&self, node: Node) -> bool {
        self.has_node(node) && !self.nodes[node as usize].broken
    }

    pub(crate) fn wear_out(&mut self, node: Node) {
        self.nodes[node as usize].worked += 1;
    }

    pub(crate) fn repair(&mut self, node: Node) {
        self.nodes[node as usize] = Wear::default();
    }
}

impl World {
    /// Решает, не сломался ли узел с прошлой проверки.
    pub(crate) fn test_node(&mut self, index: usize, node: Node) {
        let drive = self.ships[index].drive;
        let wear = &mut self.ships[index].nodes[node as usize];
        if wear.broken || wear.worked == wear.checked {
            return;
        }
        let risk = wear.risk(node, drive);
        wear.checked = wear.worked;
        if self.dice.happens(risk) {
            self.break_node(index, node);
        }
    }

    pub(crate) fn break_node(&mut self, index: usize, node: Node) {
        let ship = self.ships[index].id;
        // О передатчике сообщить уже нечем: старатель должен сам заметить, что корабль молчит.
        if node != Node::Transmitter {
            self.report(index, News::Broken { ship, node });
        }
        self.stop_repeating(index);
        self.ships[index].nodes[node as usize].broken = true;
    }

    /// Чинит узел запчастью с любого своего корабля, который стоит рядом.
    pub(crate) fn repair(&mut self, index: usize, node: Node) -> Result<(), Refusal> {
        if !self.ships[index].has_node(node) {
            return Err(Refusal::WrongShip);
        }
        let place = self.ships[index].place();
        let giver = (0..self.ships.len())
            .find(|other| {
                let near = *other == index || (place.is_some() && self.ships[*other].place() == place);
                near && self.ships[*other].owner == self.ships[index].owner
                    && self.ships[*other].parts.count(node) > 0
            })
            .ok_or(Refusal::NoPart)?;
        self.ships[giver].parts.take(node);
        self.ships[index].repair(node);
        self.report(index, News::Repaired { ship: self.ships[index].id, node });
        Ok(())
    }

    /// Делится зарядом с соседом: отдаёт не больше половины своего.
    pub(crate) fn charge(&mut self, from: usize, to: usize) -> Result<(), Refusal> {
        if from == to
            || self.ships[from].place().is_none()
            || self.ships[from].place() != self.ships[to].place()
        {
            return Err(Refusal::NotTogether);
        }
        let lack = self.ships[to].battery_capacity() - self.ships[to].battery;
        let given = lack.min(self.ships[from].battery / 2);
        self.ships[from].battery -= given;
        self.ships[to].battery += given;
        self.report(to, News::Charged { ship: self.ships[to].id });
        Ok(())
    }

    /// Спасатель на месте: чинит, заряжает и делится горючим. `false` – застрявшего здесь нет.
    pub(crate) fn help(&mut self, index: usize, ship: ShipId, part: Option<Node>, fuel: Mass) -> bool {
        let Some(target) = self.ship_index(ship) else { return false };
        if self.ships[target].place() != self.ships[index].place() {
            return false;
        }
        if let Some(node) = part {
            // Если запчасть не понадобилась или не подошла, она останется в трюме.
            let _ = self.repair(target, node);
        }
        let _ = self.charge(index, target);
        let room = (self.ships[target].upgrades.tank_capacity() - self.ships[target].propellant).or_zero();
        // Метан в водяной двигатель не зальёшь, и наоборот.
        let same = self.ships[index].drive.burns_water() == self.ships[target].drive.burns_water();
        let given = if same { fuel.min(room).min(self.ships[index].propellant) } else { Mass::ZERO };
        self.ships[index].propellant -= given;
        self.ships[target].propellant += given;
        self.report(index, News::Helped { ship: self.ships[index].id, target: ship });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risk_grows_with_wear() {
        let risk_after = |days: i64| {
            let checked = days * DAY;
            Wear { broken: false, worked: checked + HOUR, checked }.risk(Node::Drill, Drive::Methane)
        };
        assert!(risk_after(1) > 0);
        assert!(risk_after(50) > 40 * risk_after(1));
    }

    #[test]
    fn hourly_checks_add_up_to_the_expected_life() {
        // Средний срок при такой вероятности – 0,886 от T.
        let mut dice = crate::dice::Dice::new(4);
        let mut total = 0;
        for _ in 0..400 {
            let mut wear = Wear::default();
            loop {
                wear.worked += HOUR;
                if dice.happens(wear.risk(Node::Engine, Drive::Methane)) {
                    break;
                }
                wear.checked = wear.worked;
            }
            total += wear.worked / DAY;
        }
        let mean = total / 400;
        assert!((165..190).contains(&mean), "{mean}");
    }
}
