//! Соседи: старатели, за которых решает компьютер. Живут по тем же правилам, что и игрок, и могут погибнуть.
//!
//! Здесь просьбы и долги, а хозяйство соседа ведёт `brain`.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::command::Refusal;
use crate::dice::BILLION;
use crate::goods::{Good, Node, Stock};
use crate::news::News;
use crate::orders::{Destination, Order, Task, pour_back, propellant_in, take_fuel};
use crate::pirates::Danger;
use crate::rocks::RockKind;
use crate::ships::ShipKind;
use crate::units::{DAY, Mass, Point, Time};
use crate::world::{ProspectorId, World};

/// Что дают в долг.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aid {
    Water,
    Oxygen,
    /// Метан и кислород к нему.
    Fuel,
}

impl Aid {
    pub const ALL: [Aid; 3] = [Aid::Water, Aid::Oxygen, Aid::Fuel];

    /// Сколько этого есть в запасе.
    pub fn available(self, stock: &Stock) -> Mass {
        match self {
            Aid::Water => stock[Good::Water],
            Aid::Oxygen => stock[Good::Oxygen],
            Aid::Fuel => propellant_in(stock),
        }
    }

    /// Из чего состоит такая масса.
    pub fn portion(self, mass: Mass) -> Stock {
        let mut stock = Stock::default();
        match self {
            Aid::Water => stock[Good::Water] = mass,
            Aid::Oxygen => stock[Good::Oxygen] = mass,
            Aid::Fuel => pour_back(crate::flight::Drive::Methane, &mut stock, mass),
        }
        stock
    }

    /// Забирает, сколько есть, но не больше `wanted`.
    pub(crate) fn take(self, stock: &mut Stock, wanted: Mass) -> Mass {
        match self {
            Aid::Water => stock.take(Good::Water, wanted),
            Aid::Oxygen => stock.take(Good::Oxygen, wanted),
            Aid::Fuel => {
                let mass = wanted.min(propellant_in(stock));
                take_fuel(crate::flight::Drive::Methane, stock, mass);
                mass
            }
        }
    }
}

/// Кто кому что должен.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Debt {
    pub lender: ProspectorId,
    pub borrower: ProspectorId,
    pub aid: Aid,
    pub mass: Mass,
    /// До какого времени ждут спокойно.
    pub due: Time,
}

/// Сосед просит в долг.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub aid: Aid,
    pub mass: Mass,
    /// Сколько он будет ждать ответа.
    pub until: Time,
}

/// Что соседи говорят и что о них слышно.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Gossip {
    /// Поселился рядом и здоровается.
    Hello,
    Asks(Request),
    /// Не дождался ответа.
    Gave,
    /// Обещал и уже отправил комбайн.
    Sends {
        aid: Aid,
        mass: Mass,
        arrive: Time,
    },
    /// Комбайн соседа привёз обещанное. `left` – сколько вы теперь должны.
    Brought {
        aid: Aid,
        mass: Mass,
        left: Mass,
    },
    /// Комбайн соседа вернул долг. `left` – сколько ещё должен он.
    Repaid {
        aid: Aid,
        mass: Mass,
        left: Mass,
    },
    /// Получил то, что вы привезли. `owes` – сколько он теперь должен, а ноль – это был ваш долг.
    Thanks {
        aid: Aid,
        mass: Mass,
        owes: Mass,
    },
    /// Напоминает о просроченном долге.
    Reminds {
        aid: Aid,
        mass: Mass,
    },
    BoughtHarvester,
    Robbed,
    FoughtOff,
    Died {
        killed: bool,
    },
}

/// То, чем сосед отличается от игрока.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Neighbour {
    /// Кто он: имя и слова знает игра.
    pub(crate) persona: usize,
    /// Чем он торгует.
    pub(crate) goal: Good,
    /// Ниже нуля – в долг не даст.
    pub(crate) trust: i64,
    pub(crate) request: Option<Request>,
    /// Когда просил в последний раз.
    pub(crate) asked: Option<Time>,
    pub(crate) greeted: bool,
}

/// Сосед, каким его знает старатель: позывные, обещания и долги.
#[derive(Clone, Debug, PartialEq)]
pub struct NeighbourView {
    pub id: ProspectorId,
    pub persona: usize,
    pub alive: bool,
    /// Модуль не отвечает: сломан передатчик или села батарея.
    pub silent: bool,
    pub place: Point,
    /// Комбайны, которые передают позывные, и где они.
    pub harvesters: Vec<Point>,
    pub request: Option<Request>,
    /// Что он должен вам и что вы ему.
    pub owes: Vec<Debt>,
    pub owed: Vec<Debt>,
    /// Даст ли в долг, если будет что.
    pub trusts: bool,
}

impl World {
    /// Селит соседей вокруг первого старателя.
    pub(crate) fn invite_neighbours(&mut self) {
        let centre = self.ship_position(self.module_index(ProspectorId(0)));
        let count = self.dice.between(NEIGHBOURS.0, NEIGHBOURS.1) as usize;
        let first = self.dice.between(0, NEIGHBOUR_GOALS.len() as i64 - 1) as usize;
        for number in 0..count {
            let home = loop {
                // Вдоль орбиты: иначе за год соседа унесёт на миллион километров.
                let side = if (number + first).is_multiple_of(2) { 1 } else { -1 };
                let along = side * self.dice.between(NEIGHBOUR_DISTANCE.0, NEIGHBOUR_DISTANCE.1);
                let across = self.dice.between(-NEIGHBOUR_ASIDE, NEIGHBOUR_ASIDE);
                let home = Point::new(centre.x + along, centre.y + across);
                let apart = self.prospectors.iter().skip(1).all(|other| {
                    let place = self.ship_position(self.module_index(other.id));
                    place.distance(home) > NEIGHBOUR_ASIDE
                });
                if apart && home.distance(Point::CERES) > CLEAR_OF_CERES {
                    break home;
                }
            };
            let persona = (first + number) % NEIGHBOUR_GOALS.len();
            let id = self.settle_at(home);
            self.hand_out_charts(id);
            // Он здесь не первый месяц: ближайшее железо уже нашёл.
            if let Some(metal) =
                self.rocks.last().filter(|rock| rock.kind == RockKind::Metal).map(|rock| rock.id)
            {
                self.reveal(id, metal);
            }
            let module = self.module_index(id);
            self.ships[module].hold[Good::Water] += Mass::tons(10);
            self.ships[module].hold[Good::Nickel] += Mass::kg(100);
            for node in [Node::Panels, Node::Transmitter, Node::Engine] {
                self.ships[module].parts.add(node);
            }
            self.note_rock(module);
            let now = self.time;
            let who = &mut self.prospectors[id.0 as usize];
            who.money += NEIGHBOUR_MONEY;
            who.danger = Danger::quiet_since(now);
            who.neighbour = Some(Neighbour {
                persona,
                goal: NEIGHBOUR_GOALS[persona],
                trust: 1,
                request: None,
                asked: None,
                greeted: false,
            });
        }
    }

    /// Тот, за кого играет человек. Пока он один.
    pub(crate) fn player(&self) -> Option<ProspectorId> {
        self.prospectors.iter().find(|who| who.neighbour.is_none() && who.alive).map(|who| who.id)
    }

    pub(crate) fn neighbour(&mut self, id: ProspectorId) -> Option<&mut Neighbour> {
        self.prospectors.get_mut(id.0 as usize)?.neighbour.as_mut()
    }

    pub(crate) fn is_neighbour(&self, id: ProspectorId) -> bool {
        self.prospectors.get(id.0 as usize).is_some_and(|who| who.neighbour.is_some())
    }

    /// Игрок слышит это от соседа или о соседе, если у обоих есть связь. О гибели сообщает Церера.
    pub(crate) fn gossip(&mut self, who: ProspectorId, what: Gossip) {
        let Some(player) = self.player() else { return };
        if self.has_radio(who) || matches!(what, Gossip::Died { .. }) {
            self.tell_by_radio(player, News::Neighbour { who, what });
        }
    }

    /// Новости соседа игрок не читает, но самое громкое разносится по эфиру.
    pub(crate) fn overhear(&mut self, who: ProspectorId, news: &News) {
        let what = match news {
            News::Killed => Gossip::Died { killed: true },
            News::Suffocated => Gossip::Died { killed: false },
            News::Plundered { .. } => Gossip::Robbed,
            News::RaidFled => Gossip::FoughtOff,
            News::Introduced { .. } => Gossip::BoughtHarvester,
            _ => return,
        };
        if matches!(what, Gossip::Died { .. }) {
            self.debts.retain(|debt| debt.lender != who && debt.borrower != who);
            if let Some(neighbour) = self.neighbour(who) {
                neighbour.request = None;
            }
        }
        self.gossip(who, what);
    }

    // --- Долги ---

    fn owed(&self, lender: ProspectorId, borrower: ProspectorId, aid: Aid) -> Mass {
        let found = |debt: &&Debt| debt.lender == lender && debt.borrower == borrower && debt.aid == aid;
        self.debts.iter().find(found).map_or(Mass::ZERO, |debt| debt.mass)
    }

    /// Записывает, что `giver` отдал `taker`: сначала гасит свой долг, остальное – в долг тому, кто взял.
    fn write_down(&mut self, giver: ProspectorId, taker: ProspectorId, aid: Aid, mass: Mass) {
        let due = self.time + DEBT_TIME;
        let mut left = mass;
        for debt in &mut self.debts {
            if debt.lender == taker && debt.borrower == giver && debt.aid == aid {
                let paid = left.min(debt.mass);
                debt.mass -= paid;
                left -= paid;
            }
        }
        // Меньше килограмма – погрешность округления.
        self.debts.retain(|debt| debt.mass >= Mass::kg(1));
        if left < Mass::kg(1) {
            return;
        }
        let same = |debt: &&mut Debt| debt.lender == giver && debt.borrower == taker && debt.aid == aid;
        match self.debts.iter_mut().find(same) {
            Some(debt) => debt.mass += left,
            None => self.debts.push(Debt { lender: giver, borrower: taker, aid, mass: left, due }),
        }
    }

    /// Комбайн привёз обещанное. Возвращает, сколько отдал, или `None`, если отдавать некому.
    pub(crate) fn hand_over_aid(
        &mut self,
        index: usize,
        to: ProspectorId,
        aid: Aid,
        mass: Mass,
    ) -> Option<Mass> {
        let giver = self.ships[index].owner;
        let home = self.module_index(to);
        let met = self.ships[home].place().is_some() && self.ships[home].place() == self.ships[index].place();
        if !met || !self.prospectors[to.0 as usize].alive {
            return None;
        }
        let mass = aid.take(&mut self.ships[index].hold, mass);
        self.ships[home].hold.add_all(aid.portion(mass));
        let debt_before = self.owed(to, giver, aid);
        self.write_down(giver, to, aid, mass);
        if self.is_neighbour(giver) {
            let what = if debt_before.is_zero() {
                Gossip::Brought { aid, mass, left: self.owed(giver, to, aid) }
            } else {
                Gossip::Repaid { aid, mass, left: self.owed(to, giver, aid) }
            };
            self.gossip(giver, what);
        }
        let owes = self.owed(giver, to, aid);
        if let Some(neighbour) = self.neighbour(to) {
            neighbour.trust = (neighbour.trust + 1).min(3);
            if neighbour.request.is_some_and(|request| request.aid == aid) {
                neighbour.request = None;
            }
            self.gossip(to, Gossip::Thanks { aid, mass, owes });
        }
        Some(mass)
    }

    fn has_overdue(&self, lender: ProspectorId, borrower: ProspectorId) -> bool {
        self.debts
            .iter()
            .any(|debt| debt.lender == lender && debt.borrower == borrower && debt.due < self.time)
    }

    fn trusts(&self, who: ProspectorId, owner: ProspectorId) -> bool {
        let calm = self.prospectors[who.0 as usize].neighbour.as_ref().is_some_and(|one| one.trust >= 0);
        calm && !self.has_overdue(who, owner)
    }

    /// Сколько сосед отдал бы, не трогая того, на чём живёт сам.
    pub(crate) fn to_spare(&self, who: ProspectorId, aid: Aid) -> Mass {
        let store = &self.ships[self.module_index(who)].hold;
        let breath = BREATH_PER_DAY.part(KEEP_BREATH_DAYS, 1);
        let (water, oxygen) = (store[Good::Water], store[Good::Oxygen]);
        match aid {
            Aid::Water => (water - KEEP_WATER).or_zero(),
            Aid::Oxygen => (oxygen - breath).or_zero(),
            Aid::Fuel => {
                let mut store = store.clone();
                store.take(Good::Oxygen, breath);
                (propellant_in(&store) - KEEP_FUEL).or_zero()
            }
        }
    }

    /// Комбайн, который может отвезти столько прямо сейчас и вернуться.
    pub(crate) fn courier(&self, who: ProspectorId, order: &Order, aid: Aid, mass: Mass) -> Option<usize> {
        (0..self.ships.len()).find(|index| {
            let ship = &self.ships[*index];
            let idle = ship.task.as_ref().is_none_or(|task| {
                matches!(task.order, Order::Mine { deliver: crate::orders::Depot::Home, .. })
            });
            if ship.owner != who || ship.kind != ShipKind::Harvester || !self.is_home(*index) || !idle {
                return false;
            }
            let Some(estimate) = self.estimate(who, ship.id, order) else { return false };
            // Дорожное горючее берут из того же запаса.
            let mut store = self.ships[self.module_index(who)].hold.clone();
            aid.take(&mut store, mass);
            ship.works(Node::Engine)
                && ship.room() >= mass
                && crate::orders::fuel_in(ship.drive, &store) >= estimate.from_home
        })
    }

    pub(crate) fn borrow_from(
        &mut self,
        owner: ProspectorId,
        from: ProspectorId,
        aid: Aid,
        mass: Mass,
    ) -> Result<(), Refusal> {
        if !self.has_radio(owner) {
            return Err(Refusal::NoRadio);
        }
        if !self.is_neighbour(from) || !self.prospectors[from.0 as usize].alive || !self.has_radio(from) {
            return Err(Refusal::NoAnswer);
        }
        let on_the_way = |ship: &crate::ships::Ship| {
            ship.owner == from
                && matches!(&ship.task, Some(Task { order: Order::Deliver { to, .. }, .. }) if *to == owner)
        };
        if self.ships.iter().any(on_the_way) {
            return Err(Refusal::AlreadyCalled);
        }
        if !self.trusts(from, owner) {
            return Err(Refusal::NoTrust);
        }
        if self.to_spare(from, aid) < mass {
            return Err(Refusal::NeighbourPoor);
        }
        let order = Order::Deliver { to: owner, aid, mass };
        let courier = self.courier(from, &order, aid, mass).ok_or(Refusal::NeighbourBusy)?;
        let arrive = self.time + self.days_to(courier, owner);
        self.ships[courier].task = Some(Task::new(order, false));
        self.gossip(from, Gossip::Sends { aid, mass, arrive });
        Ok(())
    }

    /// Сколько лететь до модуля этого старателя.
    fn days_to(&self, index: usize, to: ProspectorId) -> Time {
        let ship = &self.ships[index];
        let fly = Order::Fly { to: Destination::Prospector(to) };
        self.estimate(ship.owner, ship.id, &fly).map_or(0, |estimate| estimate.duration)
    }

    /// Старатель отказал соседу или не ответил.
    pub(crate) fn decline(&mut self, who: ProspectorId) -> Result<(), Refusal> {
        let neighbour = self.neighbour(who).ok_or(Refusal::NoAnswer)?;
        neighbour.request.take().ok_or(Refusal::Nothing)?;
        neighbour.trust -= 1;
        Ok(())
    }

    /// Сутки соседских отношений: просроченные просьбы и долги, забытые обиды.
    pub(crate) fn keep_accounts(&mut self, who: ProspectorId) {
        let now = self.time;
        let Some(player) = self.player() else { return };
        let Some(neighbour) = self.neighbour(who) else { return };
        if neighbour.trust < 1 && now % GRUDGE_TIME < DAY {
            neighbour.trust += 1;
        }
        // Если помощь уже летит, он подождёт.
        let expired = neighbour.request.is_some_and(|request| request.until < now);
        if expired && !self.is_coming(player, who) {
            let _ = self.decline(who);
            self.gossip(who, Gossip::Gave);
        }
        let overdue = self
            .debts
            .iter()
            .find(|debt| {
                debt.lender == who && debt.borrower == player && debt.due < now && now - debt.due < DAY
            })
            .map(|debt| (debt.aid, debt.mass));
        if let Some((aid, mass)) = overdue {
            self.gossip(who, Gossip::Reminds { aid, mass });
        }
    }

    /// Везёт ли кто-нибудь из кораблей `from` помощь старателю `to`.
    pub(crate) fn is_coming(&self, from: ProspectorId, to: ProspectorId) -> bool {
        self.ships.iter().any(|ship| {
            ship.owner == from
                && matches!(&ship.task, Some(Task { order: Order::Deliver { to: whom, .. }, .. }) if *whom == to)
        })
    }

    /// Просит игрока, если давно не просил и никто другой сейчас не просит.
    pub(crate) fn ask(&mut self, who: ProspectorId, aid: Aid, mass: Mass) -> bool {
        let now = self.time;
        let Some(player) = self.player() else { return false };
        let crowd = self
            .prospectors
            .iter()
            .any(|one| one.neighbour.as_ref().is_some_and(|one| one.request.is_some()));
        if crowd || !self.has_radio(who) || !self.has_radio(player) || self.is_coming(player, who) {
            return false;
        }
        let Some(neighbour) = self.neighbour(who) else { return false };
        if neighbour.asked.is_some_and(|before| now - before < ASK_AGAIN) {
            return false;
        }
        let request = Request { aid, mass, until: now + ASK_WAIT };
        (neighbour.asked, neighbour.request) = (Some(now), Some(request));
        self.gossip(who, Gossip::Asks(request));
        true
    }

    /// У соседа потекли баки: в Поясе это случается. Если комбайн в рейсе, накопать воды некому, и он просит в долг.
    pub(crate) fn maybe_leak(&mut self, who: ProspectorId) {
        if !self.dice.happens(BILLION / LEAK_EVERY_DAYS) {
            return;
        }
        let home = self.module_index(who);
        let stock = &mut self.ships[home].hold;
        let keep = BREATH_PER_DAY.part(LEAK_LEAVES_DAYS, 1);
        stock[Good::Oxygen] = stock[Good::Oxygen].min(keep);
        stock[Good::Water] = Mass::ZERO;
    }

    pub(crate) fn neighbour_views(&self, owner: ProspectorId) -> Vec<NeighbourView> {
        let debts = |lender: ProspectorId, borrower: ProspectorId| {
            let mine = |debt: &&Debt| debt.lender == lender && debt.borrower == borrower;
            self.debts.iter().filter(mine).cloned().collect::<Vec<_>>()
        };
        let heard = |index: &usize| {
            let ship = &self.ships[*index];
            ship.kind == ShipKind::Harvester && ship.has_power() && ship.works(Node::Transmitter)
        };
        let of = |who: &crate::world::Prospector| {
            let neighbour = who.neighbour.as_ref()?;
            let own = (0..self.ships.len()).filter(|index| self.ships[*index].owner == who.id);
            Some(NeighbourView {
                id: who.id,
                persona: neighbour.persona,
                alive: who.alive,
                silent: !self.has_radio(who.id),
                place: self.ship_position(self.module_index(who.id)),
                harvesters: own.filter(heard).map(|index| self.ship_position(index)).collect(),
                request: neighbour.request,
                owes: debts(owner, who.id),
                owed: debts(who.id, owner),
                trusts: self.trusts(who.id, owner),
            })
        };
        self.prospectors.iter().filter(|who| who.id != owner).filter_map(of).collect()
    }
}
