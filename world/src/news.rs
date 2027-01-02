//! События мира. Фразы для журнала складывает игра, мир отдаёт только факты.

use serde::{Deserialize, Serialize};

use crate::ceres::{Purchase, Warehouse};
use crate::charts::Body;
use crate::city::CityNews;
use crate::flight::Drive;
use crate::goods::{Good, Node, Stock};
use crate::neighbours::{Aid, Gossip};
use crate::pirates::Threat;
use crate::rocks::{RockId, RockKind};
use crate::ships::{Place, Ship, ShipId, ShipKind, Upgrade};
use crate::units::{Mass, Time};
use crate::world::{ProspectorId, World};

/// Почему приказ не выполнен.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Failure {
    NoFuel,
    /// Горючего не хватает только из-за груза: если выбросить столько, комбайн долетит.
    Overloaded {
        excess: Mass,
    },
    /// На астероиде нет того, за чем прилетели.
    NothingToMine,
    /// Модуля нет там, где его ждали.
    NobodyHome,
    /// Нечего грузить.
    NothingToLoad,
    NoPart,
    BrokenEngine,
    BrokenDrill,
    /// Ионному двигателю нужен ток от панелей.
    BrokenPanels,
    /// С ионной тягой от пиратов не уйти.
    TooSlowToFlee,
    /// Того, кого летели выручать, на месте нет.
    ShipNotFound,
    /// Соседа, которому везли помощь, на месте нет.
    NeighbourGone,
    RockNotFound,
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
    /// Топливо слили обратно на склад.
    Drained {
        ship: ShipId,
        mass: Mass,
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
        /// Сколько досталось старателю.
        money: i64,
        /// Сколько удержали в счёт долга.
        held: i64,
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
    /// Сигнал бедствия принят, сосед вылетел.
    HelpComing {
        arrive: Time,
        on_credit: bool,
    },
    /// Сосед прилетел и выгрузил кислород.
    HelpCame,
    /// Он же заправил застрявший комбайн.
    HelpRefueled {
        ship: ShipId,
        mass: Mass,
    },
    /// Груз выброшен за борт.
    Dumped {
        ship: ShipId,
        cargo: Stock,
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
    /// На Церере поставили другой двигатель. `refund` – сколько вернули за слитое из баков.
    Refitted {
        ship: ShipId,
        drive: Drive,
        paid: i64,
        refund: i64,
    },
    /// К первому двигателю поставили второй.
    EngineAdded {
        ship: ShipId,
        drive: Drive,
        paid: i64,
    },
    Upgraded {
        ship: ShipId,
        what: Upgrade,
        paid: i64,
    },
    /// Груз и запчасти перешли с корабля на корабль.
    Transferred {
        from: ShipId,
        to: ShipId,
        cargo: Warehouse,
    },
    /// Корабль повернул назад.
    TurnedBack {
        ship: ShipId,
        to: Place,
        arrive: Time,
    },
    Introduced {
        ship: ShipId,
    },
    /// Говорит сосед, или говорят о нём.
    Neighbour {
        who: ProspectorId,
        what: Gossip,
    },
    /// Комбайн отдал соседу то, что вёз.
    AidGiven {
        ship: ShipId,
        to: ProspectorId,
        aid: Aid,
        mass: Mass,
    },
    /// Новость с Цереры, добрая.
    City(CityNews),
    /// Сломался узел. О передатчике такой новости не бывает.
    Broken {
        ship: ShipId,
        node: Node,
    },
    Repaired {
        ship: ShipId,
        node: Node,
    },
    Charged {
        ship: ShipId,
    },
    Helped {
        ship: ShipId,
        target: ShipId,
    },
    Printed {
        node: Node,
    },
    /// Переработчику не хватает сырья.
    ProcessorStarved,
    OxygenLow {
        days: i64,
    },
    Suffocated,
    /// Астероида на месте нет, корабль его ищет.
    Searching {
        ship: ShipId,
        rock: RockId,
    },
    RockSeen {
        rock: RockId,
    },
    SpectrumTaken {
        rock: RockId,
        kind: RockKind,
    },
    /// Рассмотрели Цереру или планету.
    BodySeen {
        body: Body,
    },
    /// Камень ушёл из окрестностей Цереры.
    RockGone {
        rock: RockId,
    },
    HeatSeen {
        ship: ShipId,
        warm: bool,
    },
    Surveyed {
        found: i64,
    },
    /// Церера предупреждает: скоро начнутся нападения.
    PirateNotice,
    /// Обзор неба заметил холодный камень, которого нет в каталоге, и он летит сюда.
    ColdRock {
        arrive: Time,
    },
    /// Радар видит корабль без позывных.
    StrangerSeen {
        arrive: Time,
    },
    /// Он зажёг факел.
    StrangerBrakes {
        arrive: Time,
    },
    /// Пираты говорят по радио.
    Threat(Threat),
    /// Дежурный приказ – стрелять, но по людям система не хочет. Номер отговорки по порядку.
    HoldingFire {
        step: usize,
    },
    /// Разрешения не дождалась и сейчас выстрелит сама.
    GaveUp,
    TargetConfirmed,
    Lasers {
        shots: i64,
        hits: i64,
    },
    Slug {
        hit: bool,
    },
    /// Выстрел в упор задел свой узел.
    HitOurselves {
        node: Node,
    },
    TheyHit {
        node: Node,
    },
    /// Пираты передумали.
    RaidFled,
    /// Модуль улетел раньше, чем они добрались.
    RaidOutrun,
    Boarding {
        until: Time,
    },
    /// Старатель отдал груз сам.
    Yielded {
        cargo: Stock,
    },
    /// Груз отняли.
    Plundered {
        cargo: Stock,
    },
    LootDropped {
        cargo: Stock,
    },
    Captured {
        money: i64,
    },
    Killed,
    /// Отлиты болванки.
    Cast {
        slugs: i64,
    },
    /// Рядом с комбайном тормозит кто-то без позывных.
    Ambushed {
        ship: ShipId,
    },
    AmbushEscaped {
        ship: ShipId,
    },
    AmbushRepelled {
        ship: ShipId,
    },
    Robbed {
        ship: ShipId,
        cargo: Stock,
    },
    /// Комбайн угнали. Его самого больше нет, осталось имя.
    Stolen {
        name: String,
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
        if self.is_neighbour(owner) {
            return self.overhear(owner, &news);
        }
        self.events.push(Event { time: self.time, owner, news });
    }

    /// Корабль сообщает новость хозяину, если его слышно.
    pub(crate) fn report(&mut self, index: usize, news: News) {
        if self.in_touch(index) {
            self.tell(self.ships[index].owner, news);
        }
    }

    /// Новость от Цереры: без передатчика в модуле её не услышать.
    pub(crate) fn tell_by_radio(&mut self, owner: ProspectorId, news: News) {
        if self.has_radio(owner) {
            self.tell(owner, news);
        }
    }

    /// Есть ли у старателя связь с внешним миром. На Церере можно договориться и без радио.
    pub(crate) fn has_radio(&self, owner: ProspectorId) -> bool {
        let home = &self.ships[self.module_index(owner)];
        can_talk(home) || home.place() == Some(Place::Ceres)
    }

    /// Есть ли связь между старателем и его кораблём.
    pub(crate) fn in_touch(&self, index: usize) -> bool {
        let ship = &self.ships[index];
        ship.kind == ShipKind::Module
            || self.is_home(index)
            || (can_talk(ship) && can_talk(&self.ships[self.module_index(ship.owner)]))
    }

    /// Забирает накопившиеся новости.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}

fn can_talk(ship: &Ship) -> bool {
    ship.has_power() && ship.works(Node::Transmitter)
}
