//! Ток: панели, батареи и те, кто их разряжает.

use crate::balance::*;
use crate::news::News;
use crate::ships::ShipKind;
use crate::world::World;

impl World {
    /// Одна секунда работы панелей и батареи.
    pub(crate) fn run_power(&mut self, index: usize) {
        let digging = self.is_digging(index);
        let ship = &mut self.ships[index];
        let (made, mut spent) = match ship.kind {
            ShipKind::Harvester => (HARVESTER_PANELS, HARVESTER_IDLE),
            ShipKind::Module => (MODULE_PANELS, MODULE_LIVING),
        };
        if digging {
            spent += DRILL_POWER;
        }
        let was_alive = ship.has_power();
        ship.battery = (ship.battery + made - spent).clamp(0, ship.battery_capacity());
        if was_alive && !ship.has_power() {
            // Последнее, что корабль успевает передать.
            self.tell(self.ships[index].owner, News::BatteryDead { ship: self.ships[index].id });
        }
    }
}
