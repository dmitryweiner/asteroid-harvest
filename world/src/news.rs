//! События мира. Фразы для журнала складывает игра, мир отдаёт только факты.

use serde::{Deserialize, Serialize};

use crate::ceres::Purchase;
use crate::goods::{Good, Stock};
use crate::ships::{Place, ShipId};
use crate::units::{Mass, Time};
use crate::world::{ProspectorId, World};

/// Почему приказ не выполнен.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Failure {
    NoFuel,
    /// На астероиде нет того, за чем прилетели.
    NothingToMine,
    /// Модуля нет там, где его ждали.
    NobodyHome,
    /// Нечего грузить.
    NothingToLoad,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum News {
    Accepted {
        ship: ShipId,
    },
    Departed {
        ship: ShipId,
        to: Place,
        arrive: Time,
    },
    Arrived {
        ship: ShipId,
        place: Place,
    },
    Refueled {
        ship: ShipId,
        mass: Mass,
        paid: i64,
    },
    LowReturnFuel {
        ship: ShipId,
    },
    Mined {
        ship: ShipId,
        good: Good,
        mass: Mass,
    },
    Exhausted {
        ship: ShipId,
        good: Good,
    },
    Loaded {
        ship: ShipId,
    },
    Unloaded {
        ship: ShipId,
        cargo: Stock,
    },
    Sold {
        ship: ShipId,
        good: Good,
        mass: Mass,
        money: i64,
    },
    Done {
        ship: ShipId,
    },
    CycleDone {
        ship: ShipId,
    },
    Failed {
        ship: ShipId,
        why: Failure,
    },
    /// Повторяющаяся задача отменена.
    RepeatStopped {
        ship: ShipId,
    },
    BatteryDead {
        ship: ShipId,
    },
    Bought {
        what: Purchase,
        money: i64,
    },
    Introduced {
        ship: ShipId,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub time: Time,
    pub owner: ProspectorId,
    pub news: News,
}

impl World {
    /// Старатель узнаёт новость сам или от Цереры.
    pub(crate) fn tell(&mut self, owner: ProspectorId, news: News) {
        self.events.push(Event { time: self.time, owner, news });
    }

    /// Корабль сообщает новость хозяину, если его слышно.
    pub(crate) fn report(&mut self, index: usize, news: News) {
        if self.in_touch(index) {
            self.tell(self.ships[index].owner, news);
        }
    }

    /// Есть ли связь между старателем и его кораблём.
    pub(crate) fn in_touch(&self, index: usize) -> bool {
        self.ships[index].kind == crate::ships::ShipKind::Module
            || self.is_home(index)
            || (self.ships[index].has_power()
                && self.ships[self.module_index(self.ships[index].owner)].has_power())
    }

    /// Забирает накопившиеся новости.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}
