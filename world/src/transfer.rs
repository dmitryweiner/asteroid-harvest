//! Перегрузка между своими кораблями, которые стоят в одном месте.

use crate::ceres::Warehouse;
use crate::command::Refusal;
use crate::goods::{Good, Node};
use crate::news::News;
use crate::units::Mass;
use crate::world::World;

impl World {
    /// Могут ли корабли перегрузиться прямо сейчас. Приказ слышит тот, кто отдаёт.
    fn side_by_side(&self, from: usize, to: usize) -> Result<(), Refusal> {
        let place = self.ships[from].place();
        if from == to || place.is_none() || place != self.ships[to].place() || !self.in_touch(from) {
            return Err(Refusal::NotTogether);
        }
        Ok(())
    }

    /// Перегружает, сколько есть и сколько поместится.
    pub(crate) fn transfer(&mut self, from: usize, to: usize, good: Good, mass: Mass) -> Result<(), Refusal> {
        self.side_by_side(from, to)?;
        if self.ships[from].hold[good].is_zero() {
            return Err(Refusal::Nothing);
        }
        let mass = mass.min(self.ships[to].room());
        let mass = self.ships[from].hold.take(good, mass);
        if mass.is_zero() {
            return Err(Refusal::NoRoom);
        }
        self.ships[to].hold[good] += mass;
        let mut cargo = Warehouse::default();
        cargo.goods[good] = mass;
        self.transferred(from, to, cargo);
        Ok(())
    }

    pub(crate) fn transfer_part(&mut self, from: usize, to: usize, node: Node) -> Result<(), Refusal> {
        self.side_by_side(from, to)?;
        if self.ships[to].room() < crate::balance::PART_MASS {
            return Err(Refusal::NoRoom);
        }
        if !self.ships[from].parts.take(node) {
            return Err(Refusal::NoPart);
        }
        self.ships[to].parts.add(node);
        let mut cargo = Warehouse::default();
        cargo.parts.add(node);
        self.transferred(from, to, cargo);
        Ok(())
    }

    fn transferred(&mut self, from: usize, to: usize, cargo: Warehouse) {
        let news = News::Transferred { from: self.ships[from].id, to: self.ships[to].id, cargo };
        self.report(from, news);
    }
}
