//! Команды старателя: единственный способ вмешаться в мир.

use serde::{Deserialize, Serialize};

use crate::base::Processor;
use crate::ceres::{Purchase, Warehouse};
use crate::charts::Look;
use crate::flight::Drive;
use crate::goods::{Good, Node, Stock};
use crate::neighbours::Aid;
use crate::news::News;
use crate::orders::{BALLAST, Destination, Order, Task, pour_back};
use crate::pirates::{Defence, Guard};
use crate::ships::{Place, ShipId, ShipKind, Upgrade};
use crate::units::Mass;
use crate::world::{ProspectorId, World};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Приказ кораблю. Если он в полёте, приказ начнётся после прилёта.
    Order {
        ship: ShipId,
        order: Order,
        repeat: bool,
        /// На каком из двух двигателей лететь. `None` – на том, который работал последним.
        drive: Option<Drive>,
    },
    Cancel {
        ship: ShipId,
    },
    Buy(Purchase),
    /// Поставить другой двигатель кораблю, который стоит на Церере.
    Refit {
        ship: ShipId,
        drive: Drive,
    },
    /// Поставить второй двигатель к первому, тоже на Церере.
    AddEngine {
        ship: ShipId,
        drive: Drive,
    },
    /// Поставить комбайну дополнительный трюм или баки, тоже на Церере.
    Upgrade {
        ship: ShipId,
        what: Upgrade,
    },
    /// Повернуть назад, туда, откуда корабль вылетел.
    TurnBack {
        ship: ShipId,
    },
    /// Перегрузить на другой свой корабль, который стоит рядом.
    Transfer {
        from: ShipId,
        to: ShipId,
        good: Good,
        mass: Mass,
    },
    TransferPart {
        from: ShipId,
        to: ShipId,
        node: Node,
    },
    /// Подать сигнал бедствия.
    CallForHelp,
    SetProcessor(Processor),
    Print(Node),
    /// Отлить болванки для рельсотрона.
    CastSlugs,
    /// Дежурный приказ противометеоритной системе.
    Guard(Guard),
    /// Попросить у соседа в долг. Он ответит сразу, а привезёт через неделю.
    Borrow {
        from: ProspectorId,
        aid: Aid,
        mass: Mass,
    },
    /// Отказать соседу, который просит.
    Decline {
        who: ProspectorId,
    },
    /// Приказ в бою.
    Defend(Defence),
    /// Навести телескоп. Прежнее наблюдение прерывается.
    Observe(Look),
    /// Починить запчастью, которая есть рядом. Исправный узел тоже можно заменить, чтобы сбросить износ.
    Repair {
        ship: ShipId,
        node: Node,
    },
    /// Долить комбайну горючего у модуля или на Церере. Кислорода на складе может не остаться.
    Refuel {
        ship: ShipId,
        mass: Mass,
    },
    /// Слить топливо из баков комбайна обратно на склад модуля, если комбайн дома.
    Drain {
        ship: ShipId,
        mass: Mass,
    },
    /// Поделиться зарядом с кораблём, который стоит рядом.
    Charge {
        from: ShipId,
        to: ShipId,
    },
    /// Выгрузить трюм комбайна на склад модуля, если он дома.
    Unload {
        ship: ShipId,
    },
    /// Выбросить весь груз комбайна за борт.
    Dump {
        ship: ShipId,
    },
    /// Выбросить столько груза, чтобы горючего в баках хватило на перелёт. Дешёвое – первым.
    Lighten {
        ship: ShipId,
    },
    /// Выбросить со склада модуля. Горючее и воздух не выбрасываются.
    Throw {
        good: Good,
        mass: Mass,
    },
    /// Продать со склада модуля, если модуль на Церере.
    Sell {
        good: Good,
        mass: Mass,
    },
    /// Забрать заказ самому, если модуль на Церере.
    PickUp,
    /// Забрать из заказа только это.
    PickSome(Warehouse),
    /// Купить столько готового горючего прямо на склад, если модуль на Церере.
    FuelUp {
        mass: Mass,
    },
}

/// Почему команда не принята. Мир при этом не меняется.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    UnknownShip,
    UnknownRock,
    TooFar,
    /// Этот корабль такого не умеет.
    WrongShip,
    NoMoney,
    NotForSale,
    /// Это горючее или воздух, такое не выбрасывают.
    Vital,
    /// Нет связи: сломан свой передатчик или села своя батарея.
    NoRadio,
    /// Старатель погиб.
    Dead,
    /// Принтер занят.
    Busy,
    NoMaterials,
    NoPart,
    /// Корабли стоят в разных местах.
    NotTogether,
    NotOnCeres,
    /// Двигатели на разном топливе вместе не ставят.
    WrongFuel,
    /// Поворачивать поздно: не хватит топлива или половина пути уже позади.
    NoWayBack,
    /// Не помещается.
    NoRoom,
    /// Нечего брать.
    Nothing,
    /// Сосед уже летит.
    AlreadyCalled,
    /// Звать на помощь рано: кислорода хватает и никто не застрял.
    NotInTrouble,
    /// Сосед не отвечает.
    NoAnswer,
    /// Сосед больше не верит: сначала верните долг или помогите ему.
    NoTrust,
    /// Соседу самому мало.
    NeighbourPoor,
    /// Комбайн соседа занят или сломан.
    NeighbourBusy,
    /// Стрелять не в кого.
    NoTarget,
    /// Из этого оружия пока не достать.
    OutOfRange,
    /// Оружие ещё не готово.
    NotReady,
    NoSlugs,
    NoIron,
    /// Не хватает заряда.
    NoPower,
}

impl World {
    pub fn execute(&mut self, owner: ProspectorId, command: Command) -> Result<(), Refusal> {
        if !self.prospectors.get(owner.0 as usize).is_some_and(|who| who.alive) {
            return Err(Refusal::Dead);
        }
        let home = self.module_index(owner);
        match command {
            Command::Order { ship, order, repeat, drive } => {
                let index = self.own_ship(owner, ship)?;
                let flies_only = matches!(order, Order::Fly { .. });
                if self.ships[index].kind == ShipKind::Module && !flies_only {
                    return Err(Refusal::WrongShip);
                }
                if let Order::Mine { rock, .. } | Order::Fly { to: Destination::Rock(rock) } = order {
                    self.chart(owner, rock).ok_or(Refusal::UnknownRock)?;
                }
                let drive = drive.filter(|drive| self.ships[index].has_drive(*drive));
                self.radio(index, Some(Task { drive, ..Task::new(order, repeat) }))
            }
            Command::Cancel { ship } => {
                let index = self.own_ship(owner, ship)?;
                self.radio(index, None)
            }
            Command::Buy(what) => self.buy(owner, what),
            Command::Refit { ship, drive } => {
                let index = self.own_ship(owner, ship)?;
                self.refit(index, drive)
            }
            Command::AddEngine { ship, drive } => {
                let index = self.own_ship(owner, ship)?;
                self.add_engine(index, drive)
            }
            Command::Upgrade { ship, what } => {
                let index = self.own_ship(owner, ship)?;
                self.upgrade(index, what)
            }
            Command::TurnBack { ship } => {
                let index = self.own_ship(owner, ship)?;
                self.turn_ship(index)
            }
            Command::Transfer { from, to, good, mass } => {
                let (from, to) = (self.own_ship(owner, from)?, self.own_ship(owner, to)?);
                self.transfer(from, to, good, mass)
            }
            Command::TransferPart { from, to, node } => {
                let (from, to) = (self.own_ship(owner, from)?, self.own_ship(owner, to)?);
                self.transfer_part(from, to, node)
            }
            Command::CallForHelp => self.call_for_help(owner),
            Command::SetProcessor(mode) => {
                self.set_processor(owner, mode);
                Ok(())
            }
            Command::Print(node) => self.print(owner, node),
            Command::CastSlugs => self.cast_slugs(owner),
            Command::Guard(guard) => {
                self.ships[home].base.as_mut().expect("у модуля есть хозяйство").guard = guard;
                Ok(())
            }
            Command::Borrow { from, aid, mass } => self.borrow_from(owner, from, aid, mass),
            Command::Decline { who } => self.decline(who),
            Command::Defend(what) => self.defend(owner, what),
            Command::Observe(look) => self.point_telescope(owner, look),
            Command::Repair { ship, node } => {
                let index = self.own_ship(owner, ship)?;
                if !self.in_touch(index) {
                    return Err(Refusal::NotTogether);
                }
                self.repair(index, node)
            }
            Command::Refuel { ship, mass } => {
                let index = self.own_ship(owner, ship)?;
                if self.ships[index].kind == ShipKind::Module {
                    return Err(Refusal::WrongShip);
                }
                let at_ceres = self.ships[index].place() == Some(Place::Ceres) && self.in_touch(index);
                let own_water = self.can_melt_cargo(index) && self.in_touch(index);
                if !self.is_home(index) && !at_ceres && !own_water {
                    return Err(Refusal::NotTogether);
                }
                let got = self.refuel(index, mass, false);
                if got.is_zero() { Err(Refusal::Nothing) } else { Ok(()) }
            }
            Command::Drain { ship, mass } => {
                let index = self.own_ship(owner, ship)?;
                if self.ships[index].kind == ShipKind::Module {
                    return Err(Refusal::WrongShip);
                }
                if !self.is_home(index) {
                    return Err(Refusal::NotTogether);
                }
                let mass = mass.min(self.ships[index].propellant);
                if mass.is_zero() {
                    return Err(Refusal::Nothing);
                }
                self.ships[index].propellant -= mass;
                pour_back(self.ships[index].drive, &mut self.ships[home].hold, mass);
                self.report(index, News::Drained { ship, mass });
                Ok(())
            }
            Command::Charge { from, to } => {
                let (from, to) = (self.own_ship(owner, from)?, self.own_ship(owner, to)?);
                if !self.in_touch(from) {
                    return Err(Refusal::NotTogether);
                }
                self.charge(from, to)
            }
            Command::Dump { ship } => {
                let index = self.own_ship(owner, ship)?;
                if self.ships[index].kind == ShipKind::Module {
                    return Err(Refusal::WrongShip);
                }
                if self.in_touch(index) {
                    let cargo = std::mem::take(&mut self.ships[index].hold);
                    self.report(index, News::Dumped { ship, cargo });
                }
                Ok(())
            }
            Command::Unload { ship } => {
                let index = self.own_ship(owner, ship)?;
                if self.ships[index].kind == ShipKind::Module {
                    return Err(Refusal::WrongShip);
                }
                if !self.is_home(index) {
                    return Err(Refusal::NotTogether);
                }
                if self.unload_at_home(index) { Ok(()) } else { Err(Refusal::Nothing) }
            }
            Command::Lighten { ship } => {
                let index = self.own_ship(owner, ship)?;
                if !self.in_touch(index) {
                    return Ok(());
                }
                let excess = self.excess_cargo(index).ok_or(Refusal::Nothing)?;
                let cargo = self.throw_out(index, excess);
                self.report(index, News::Dumped { ship, cargo });
                Ok(())
            }
            Command::Throw { good, mass } => {
                if !BALLAST.contains(&good) {
                    return Err(Refusal::Vital);
                }
                let mut cargo = Stock::default();
                cargo[good] = self.ships[home].hold.take(good, mass);
                if cargo.is_empty() {
                    return Err(Refusal::Nothing);
                }
                self.tell(owner, News::Dumped { ship: self.ships[home].id, cargo });
                Ok(())
            }
            Command::Sell { good, mass } => {
                if self.ships[home].place() != Some(Place::Ceres) {
                    return Err(Refusal::NotOnCeres);
                }
                self.sell(home, good, mass);
                Ok(())
            }
            Command::FuelUp { mass } => {
                if self.ships[home].place() != Some(Place::Ceres) {
                    return Err(Refusal::NotOnCeres);
                }
                self.fuel_up(owner, home, mass)
            }
            Command::PickUp | Command::PickSome(_) => {
                let pick = if let Command::PickSome(pick) = &command { Some(pick) } else { None };
                if self.ships[home].place() != Some(Place::Ceres) {
                    return Err(Refusal::NotOnCeres);
                }
                if self.load_purchases(home, pick) { Ok(()) } else { Err(Refusal::Nothing) }
            }
        }
    }

    fn own_ship(&self, owner: ProspectorId, id: ShipId) -> Result<usize, Refusal> {
        self.ship_index(id).filter(|index| self.ships[*index].owner == owner).ok_or(Refusal::UnknownShip)
    }

    /// Передаёт приказ. Если корабль не слышит, об этом никто не сообщает: он просто не отвечает.
    fn radio(&mut self, index: usize, task: Option<Task>) -> Result<(), Refusal> {
        if self.in_touch(index) {
            self.ships[index].task = task;
            self.report(index, News::Accepted { ship: self.ships[index].id });
            Ok(())
        } else if self.has_radio(self.ships[index].owner) {
            Ok(())
        } else {
            Err(Refusal::NoRadio)
        }
    }
}
