//! Сигнал бедствия: сосед, который прилетает через неделю.

use crate::balance::*;
use crate::ceres::{cost_of, fuel_cents};
use crate::command::Refusal;
use crate::flight::burn_to_arrive_with;
use crate::goods::Good;
use crate::news::News;
use crate::orders::fuel_in;
use crate::ships::{Place, ShipKind};
use crate::units::Mass;
use crate::world::{ProspectorId, World};

impl World {
    /// Сколько горючего нужно комбайну, чтобы выбраться из тупика. Ноль – он справится сам.
    pub(crate) fn aid_for(&self, index: usize) -> Mass {
        let ship = &self.ships[index];
        let Some(place) = ship.place() else { return Mass::ZERO };
        if ship.kind == ShipKind::Module {
            return Mass::ZERO;
        }
        if self.is_home(index) {
            let has_water = match place {
                Place::Rock(id) => self.rock(id).is_some_and(|rock| !rock.deposit[Good::Water].is_zero()),
                Place::Ceres | Place::Void(_) => false,
            };
            // Где есть вода, горючее со временем сделает переработчик.
            if has_water || place == Place::Ceres {
                return Mass::ZERO;
            }
            let store = &self.ships[self.module_index(ship.owner)].hold;
            let enough = if ship.drive.burns_water() { SOS_HOME_WATER } else { SOS_HOME_PROPELLANT };
            return (enough - ship.propellant - fuel_in(ship.drive, store)).or_zero();
        }
        // Пустому долететь домой, и немного сверху, чтобы хватило и после округления.
        let need = if ship.drive.burns_water() {
            self.water_home(index, Mass::ZERO)
        } else {
            burn_to_arrive_with(ship.dry_mass() + ship.parts.mass()) + Mass::kg(10)
        };
        // Воду из трюма комбайн зальёт в баки сам.
        let water = if ship.drive.burns_water() { ship.hold[Good::Water] } else { Mass::ZERO };
        let lack = (need - ship.propellant - water).or_zero();
        let money = self.prospectors[ship.owner.0 as usize].money;
        if place == Place::Ceres && cost_of(lack, fuel_cents(ship.drive)) <= money {
            Mass::ZERO
        } else {
            lack
        }
    }

    /// Кому сосед поможет горючим. О молчащих комбайнах он не знает.
    fn stranded(&self, owner: ProspectorId) -> Vec<(usize, Mass)> {
        (0..self.ships.len())
            .filter(|index| self.ships[*index].owner == owner && self.in_touch(*index))
            .map(|index| (index, self.aid_for(index)))
            .filter(|(_, aid)| !aid.is_zero())
            .collect()
    }

    pub(crate) fn call_for_help(&mut self, owner: ProspectorId) -> Result<(), Refusal> {
        if !self.has_radio(owner) {
            return Err(Refusal::NoRadio);
        }
        if self.prospectors[owner.0 as usize].help_at.is_some() {
            return Err(Refusal::AlreadyCalled);
        }
        let oxygen = self.ships[self.module_index(owner)].hold[Good::Oxygen];
        if crate::base::breath_days(oxygen) >= SOS_BREATH_DAYS && self.stranded(owner).is_empty() {
            return Err(Refusal::NotInTrouble);
        }
        let arrive = self.time + SOS_WAIT;
        let who = &mut self.prospectors[owner.0 as usize];
        who.help_at = Some(arrive);
        // Последние деньги не забирают: на них ещё покупать горючее.
        let on_credit = who.money < SOS_COST;
        if on_credit {
            who.debt += SOS_COST;
        } else {
            who.money -= SOS_COST;
        }
        self.tell(owner, News::HelpComing { arrive, on_credit });
        Ok(())
    }

    /// Прилетел ли сосед. Застрявших вдали он заправляет в ту же минуту, как будто по дороге: это упрощение.
    pub(crate) fn receive_help(&mut self, who: usize) {
        let prospector = &mut self.prospectors[who];
        if !prospector.alive || prospector.help_at.is_none_or(|time| time > self.time) {
            return;
        }
        prospector.help_at = None;
        let owner = prospector.id;
        let stranded = self.stranded(owner);
        let home = self.module_index(owner);
        self.ships[home].hold[Good::Oxygen] += BREATH_PER_DAY.part(SOS_BREATH_DAYS, 1);
        self.tell(owner, News::HelpCame);
        for (index, aid) in stranded {
            self.ships[index].propellant += aid;
            self.tell(owner, News::HelpRefueled { ship: self.ships[index].id, mass: aid });
        }
    }
}
