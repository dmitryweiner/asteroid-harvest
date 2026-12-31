//! Ток: панели, батареи и те, кто их разряжает.

use crate::balance::*;
use crate::flight::Drive;
use crate::goods::Node;
use crate::news::News;
use crate::ships::ShipKind;
use crate::world::World;

impl World {
    /// Одна секунда работы панелей, батареи и всего, что от них питается.
    pub(crate) fn run_power(&mut self, index: usize) {
        let digging = self.is_digging(index);
        let ship = &mut self.ships[index];
        ship.wear_out(Node::Panels);
        ship.wear_out(Node::Transmitter);
        let made = match ship.kind {
            _ if !ship.works(Node::Panels) => 0,
            // Панели ионного двигателя в полёте работают на тягу.
            ShipKind::Harvester if ship.drive == Drive::Ion && ship.place().is_some() => {
                HARVESTER_PANELS + ION_PANELS
            }
            ShipKind::Harvester => HARVESTER_PANELS,
            ShipKind::Module => MODULE_PANELS,
        };
        let reactor = ship.drive == Drive::Fusion && ship.place().is_some() && ship.works(Node::Engine);
        let made = if reactor { made + REACTOR_POWER } else { made };
        // Ионному двигателю модуля нужен весь ток: переработчику ничего не остаётся.
        let thrusting = ship.kind == ShipKind::Module && ship.drive == Drive::Ion && ship.place().is_none();
        let mut spent = match ship.kind {
            ShipKind::Harvester => HARVESTER_IDLE,
            ShipKind::Module => MODULE_LIVING,
        };
        if digging {
            spent += DRILL_POWER;
            ship.wear_out(Node::Drill);
        }
        if ship.has_power() && ship.base.as_ref().is_some_and(|base| base.printing.is_some()) {
            spent += PRINTER_POWER;
            self.run_printer(index);
        }
        if self.ships[index].has_power()
            && self.ships[index].base.as_ref().is_some_and(|base| base.casting.is_some())
        {
            spent += PRINTER_POWER;
            self.run_casting(index);
        }
        if self.ships[index].has_power()
            && self.ships[index].base.as_ref().is_some_and(|base| base.telescope.is_some())
        {
            spent += TELESCOPE_POWER;
            self.run_telescope(index);
        }
        let ship = &self.ships[index];
        if ship.kind == ShipKind::Module && ship.has_power() && !thrusting {
            // Переработчику достаётся то, что осталось от панелей. От батареи он не работает: её хватило бы на пять часов.
            let charging = (ship.battery_capacity() - ship.battery).min(MODULE_CHARGING);
            spent += self.run_processor(index, made - spent - charging);
        }
        let ship = &mut self.ships[index];
        let was_alive = ship.has_power();
        ship.battery = (ship.battery + made - spent).clamp(0, ship.battery_capacity());
        if was_alive && ship.battery == 0 {
            // Последнее, что корабль успевает передать, если есть чем.
            ship.battery = 1;
            self.report(index, News::BatteryDead { ship: self.ships[index].id });
            self.note_if_in_touch(index);
            self.ships[index].battery = 0;
        }
    }
}
