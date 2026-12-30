//! Команды старателя: единственный способ вмешаться в мир.

use serde::{Deserialize, Serialize};

use crate::ceres::Purchase;
use crate::news::News;
use crate::orders::{Order, Task};
use crate::ships::{ShipId, ShipKind};
use crate::world::{ProspectorId, World};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Приказ кораблю. Если он в полёте, приказ начнётся после прилёта.
    Order {
        ship: ShipId,
        order: Order,
        repeat: bool,
    },
    Cancel {
        ship: ShipId,
    },
    Buy(Purchase),
}

/// Почему команда не принята. Мир при этом не меняется.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    UnknownShip,
    /// Этот корабль такого не умеет.
    WrongShip,
    NoMoney,
    NotForSale,
}

impl World {
    pub fn execute(&mut self, owner: ProspectorId, command: Command) -> Result<(), Refusal> {
        match command {
            Command::Order { ship, order, repeat } => {
                let index = self.own_ship(owner, ship)?;
                let flies_only = matches!(order, Order::Fly { .. });
                if self.ships[index].kind == ShipKind::Module && !flies_only {
                    return Err(Refusal::WrongShip);
                }
                self.radio(index, Some(Task::new(order, repeat)));
                Ok(())
            }
            Command::Cancel { ship } => {
                let index = self.own_ship(owner, ship)?;
                self.radio(index, None);
                Ok(())
            }
            Command::Buy(what) => self.buy(owner, what),
        }
    }

    fn own_ship(&self, owner: ProspectorId, id: ShipId) -> Result<usize, Refusal> {
        self.ship_index(id).filter(|index| self.ships[*index].owner == owner).ok_or(Refusal::UnknownShip)
    }

    /// Передаёт приказ. Если корабль не слышит, об этом никто не сообщает: он просто не отвечает.
    fn radio(&mut self, index: usize, task: Option<Task>) {
        if self.in_touch(index) {
            self.ships[index].task = task;
            self.report(index, News::Accepted { ship: self.ships[index].id });
        }
    }
}
