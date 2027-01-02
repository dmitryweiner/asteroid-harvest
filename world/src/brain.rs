//! Как сосед ведёт хозяйство. Пользуется тем же, чем игрок: представлением и командами.

use crate::balance::*;
use crate::base::Processor;
use crate::ceres::Purchase;
use crate::charts::Look;
use crate::command::Command;
use crate::goods::{Good, Node};
use crate::neighbours::{Aid, Gossip};
use crate::orders::{Depot, Destination, Order};
use crate::rocks::{RockId, RockKind};
use crate::ships::{Location, Place, ShipId};
use crate::units::{DAY, Mass};
use crate::view::{RockView, ShipView, View};
use crate::world::{ProspectorId, World};

impl World {
    /// Раз в несколько часов сосед смотрит на пульт. Соседи делают это в разное время.
    pub(crate) fn run_neighbour(&mut self, who: usize) {
        let id = ProspectorId(who as u32);
        let shift = who as i64 * 40 * 60;
        if (self.time + shift) % NEIGHBOUR_LOOKS != 0
            || !self.is_neighbour(id)
            || !self.prospectors[who].alive
        {
            return;
        }
        let Some(neighbour) = self.neighbour(id) else { return };
        let goal = neighbour.goal;
        if !std::mem::replace(&mut neighbour.greeted, true) {
            self.gossip(id, Gossip::Hello);
        }
        if (self.time + shift) % DAY == 0 {
            self.keep_accounts(id);
            self.maybe_leak(id);
        }
        self.keep_house(id);
        self.look_for_rocks(id, goal);
        self.cry_for_help(id);
        for ship in self.view(id).ships.iter().skip(1).map(|ship| ship.id) {
            // Каждый раз смотрим заново: предыдущий комбайн уже что-то взял со склада.
            let view = self.view(id);
            if let Some(ship) = view.ship(ship)
                && self.employ(id, goal, &view, ship)
            {
                // Горючее возьмут при вылете, а до тех пор второму комбайну кажется, что его хватит и ему.
                break;
            }
        }
    }

    fn send(&mut self, id: ProspectorId, command: Command) -> bool {
        self.execute(id, command).is_ok()
    }

    /// Переработчик, принтер, починка, покупки.
    fn keep_house(&mut self, id: ProspectorId) {
        let view = self.view(id);
        let hold = &view.module().report.hold;
        let (water, hydrocarbons) = (!hold[Good::Water].is_zero(), !hold[Good::Hydrocarbons].is_zero());
        let mode = match () {
            _ if water && view.breath_days < 2 * KEEP_BREATH_DAYS => Processor::Oxygen,
            _ if water && hydrocarbons => Processor::Fuel,
            _ => Processor::Off,
        };
        if view.base.processor != mode {
            self.send(id, Command::SetProcessor(mode));
        }
        for ship in view.ships.iter().filter(|ship| ship.home) {
            for node in Node::ALL {
                let spare = view.module().report.parts.count(node) > 0;
                let worn = ship.report.broken.contains(&node) || ship.report.wear[node as usize] > 60;
                if spare && worn {
                    self.send(id, Command::Repair { ship: ship.id, node });
                }
            }
        }
        if view.base.slugs <= FIRST_SLUGS / 2 {
            self.send(id, Command::CastSlugs);
        }
        let iron = hold[Good::Iron] + view.warehouse.goods[Good::Iron];
        if iron < Mass::kg(50) && view.money > 10_000 {
            self.send(id, Command::Buy(Purchase::Good(Good::Iron, Mass::tons(1))));
        }
        if let Some(node) = wanted_part(&view) {
            self.send(id, Command::Print(node));
        }
        if view.money > HARVESTER_PRICE + 50_000 && view.harvesters().count() < 2 {
            self.send(id, Command::Buy(Purchase::Harvester));
        }
    }

    /// Железному соседу нужны свежие данные о железных камнях.
    fn look_for_rocks(&mut self, id: ProspectorId, goal: Good) {
        let view = self.view(id);
        if !matches!(goal, Good::Iron | Good::Nickel) || view.base.telescope.is_some() {
            return;
        }
        if let Some(rock) = metal(&view, goal) {
            if view.time - rock.chart.seen > 5 * DAY {
                self.send(id, Command::Observe(Look::Visible(rock.chart.rock)));
            }
            return;
        }
        let here = view.module().place;
        let unknown = view.rocks.iter().filter(|rock| rock.chart.kind.is_none());
        let nearest = unknown.min_by_key(|rock| rock.place.distance(here)).map(|rock| rock.chart.rock);
        if !nearest.is_some_and(|rock| self.send(id, Command::Observe(Look::Spectrum(rock)))) {
            self.send(id, Command::Observe(Look::Survey));
        }
    }

    /// Сначала просит у игрока, а если совсем плохо, подаёт сигнал бедствия.
    fn cry_for_help(&mut self, id: ProspectorId) {
        let view = self.view(id);
        let breath = view.breath_days;
        let hold = &view.module().report.hold;
        // Пока комбайн дома и цел, воды он накопает сам.
        let digger = view.harvesters().any(|ship| ship.home && !ship.report.broken.contains(&Node::Drill));
        let stuck = view.harvesters().any(|ship| ship.stranded);
        if !digger && view.help_at.is_none() {
            if breath < KEEP_BREATH_DAYS && hold[Good::Water] < Mass::tons(1) {
                // Воду он разложит сам, но половина просит сразу кислород.
                if id.0.is_multiple_of(2) {
                    self.ask(id, Aid::Water, Mass::tons(2));
                } else {
                    self.ask(id, Aid::Oxygen, Mass::kg(200));
                }
            } else if stuck && Aid::Fuel.available(hold) < Mass::tons(5) {
                self.ask(id, Aid::Fuel, Mass::tons(5));
            }
        }
        if breath < 15 || (stuck && breath < KEEP_BREATH_DAYS) {
            self.send(id, Command::CallForHelp);
        }
    }

    /// Находит комбайну дело. Возвращает, отправил ли его в путь со склада.
    fn employ(&mut self, id: ProspectorId, goal: Good, view: &View, ship: &ShipView) -> bool {
        let Location::At(place) = ship.report.location else { return false };
        if !ship.in_touch {
            return false;
        }
        if let Some(task) = &ship.report.task {
            // Копает груз для Цереры, а горючее или воздух тем временем кончились: пусть сначала поможет дома.
            let leaves = ship.home && matches!(task.order, Order::Mine { deliver: Depot::Ceres, .. });
            let estimate = self.estimate(id, ship.id, &task.order).filter(|_| leaves);
            if estimate.is_some_and(|estimate| estimate.breath_days < KEEP_BREATH_DAYS) {
                self.send(id, Command::Cancel { ship: ship.id });
            }
            return false;
        }
        let order = |order| Command::Order { ship: ship.id, order, repeat: false, drive: None };
        if !ship.home {
            if ship.excess.is_some() {
                self.send(id, Command::Lighten { ship: ship.id });
            }
            if place == Place::Ceres {
                self.shop(id);
            }
            let full = !self.view(id).warehouse.is_empty();
            let back = Order::Fly { to: Destination::Home };
            self.send(id, order(if place == Place::Ceres && full { Order::Collect } else { back }));
            return false;
        }
        // После неудачного рейса трюм полон, и копать в него некуда.
        self.send(id, Command::Unload { ship: ship.id });
        if let Some((other, part)) = stranded(view).filter(|(other, _)| *other != ship.id) {
            let fuel = Mass::tons(6);
            return self.send(id, order(Order::Rescue { ship: other, part: Some(part), fuel }));
        }
        if ship.report.broken.contains(&Node::Drill) {
            if view.warehouse.parts.count(Node::Drill) == 0 {
                self.send(id, Command::Buy(Purchase::Part(Node::Drill)));
            }
            // Если на дорогу уйдёт последний кислород, лучше дождаться помощи.
            let estimate = self.estimate(id, ship.id, &Order::Collect);
            return estimate.is_some_and(|estimate| estimate.breath_days > 20)
                && self.send(id, order(Order::Collect));
        }
        if let Some(repay) = self.debt_to_repay(id) {
            return self.send(id, order(repay));
        }
        let Some(rock) = home_rock(view) else { return false };
        let hold = &view.module().report.hold;
        let mine = |good, tons, deliver| Order::Mine { rock, good, amount: Mass::tons(tons), deliver };
        if hold[Good::Water] < Mass::tons(10) {
            self.send(id, order(mine(Good::Water, 20, Depot::Home)));
            return false;
        }
        if hold[Good::Hydrocarbons] < Mass::tons(2) {
            self.send(id, order(mine(Good::Hydrocarbons, 5, Depot::Home)));
            return false;
        }
        let trip = match metal(view, goal).filter(|_| goal != Good::Hydrocarbons) {
            Some(rock) if view.time - rock.chart.seen < 6 * DAY => Order::Mine {
                rock: rock.chart.rock,
                good: goal,
                amount: Mass::tons(20),
                deliver: Depot::Ceres,
            },
            // Каталог ещё обновляется.
            Some(_) => return false,
            None => mine(Good::Hydrocarbons, 20, Depot::Ceres),
        };
        let Some(estimate) = self.estimate(id, ship.id, &trip) else { return false };
        let ready = estimate.from_home.part(1, PROPELLANT_PARTS) <= hold[Good::Methane];
        // Тот, кто ещё копает груз для Цереры, тоже возьмёт горючее: на двоих его считать нельзя.
        let queue = view.harvesters().any(|other| {
            let leaves = |order: &Order| matches!(order, Order::Mine { deliver: Depot::Ceres, .. });
            other.id != ship.id
                && other.home
                && other.report.task.as_ref().is_some_and(|task| leaves(&task.order))
        });
        if ready && !queue && estimate.breath_days > 90 {
            return self.send(id, order(trip));
        } else if hold[Good::Water] < Mass::tons(60) {
            self.send(id, order(mine(Good::Water, 20, Depot::Home)));
        } else if hold[Good::Hydrocarbons] < Mass::tons(12) {
            self.send(id, order(mine(Good::Hydrocarbons, 5, Depot::Home)));
        }
        false
    }

    /// Покупает запчасти, пока комбайн стоит на Церере.
    fn shop(&mut self, id: ProspectorId) {
        for _ in 0..Node::ALL.len() {
            let view = self.view(id);
            let Some(node) = wanted_part(&view).filter(|_| view.money > PART_PRICE + 4000) else { return };
            if !self.send(id, Command::Buy(Purchase::Part(node))) {
                return;
            }
        }
    }

    /// Долг, который пора и есть чем вернуть.
    fn debt_to_repay(&self, id: ProspectorId) -> Option<Order> {
        let player = self.player()?;
        let debt = self.debts.iter().find(|debt| {
            debt.borrower == id && debt.lender == player && self.to_spare(id, debt.aid) >= debt.mass
        })?;
        let order = Order::Deliver { to: player, aid: debt.aid, mass: debt.mass };
        self.courier(id, &order, debt.aid, debt.mass).map(|_| order)
    }
}

/// Чего нет ни на складе, ни в заказе: сначала сломанное, потом то, без чего нельзя.
fn wanted_part(view: &View) -> Option<Node> {
    let printing = view.base.printing.as_ref().map(|printing| printing.node);
    let have = |node: Node| {
        view.warehouse.parts.count(node) > 0
            || view.ships.iter().any(|ship| ship.report.parts.count(node) > 0)
            || printing == Some(node)
    };
    let broken = view.ships.iter().flat_map(|ship| ship.report.broken.iter().copied());
    broken
        .chain([Node::Panels, Node::Transmitter, Node::Engine, Node::Drill, Node::Processor])
        .find(|node| !have(*node))
}

/// Железный камень, который ближе всех.
fn metal(view: &View, goal: Good) -> Option<&RockView> {
    let here = view.module().place;
    let rich = view.rocks.iter().filter(|rock| {
        let left = rock.chart.deposit.as_ref().is_none_or(|deposit| deposit[goal] > Mass::tons(5));
        rock.chart.kind == Some(RockKind::Metal) && left
    });
    rich.min_by_key(|rock| rock.place.distance(here))
}

fn home_rock(view: &View) -> Option<RockId> {
    match view.module().report.location {
        Location::At(Place::Rock(rock)) => Some(rock),
        _ => None,
    }
}

/// Кого пора выручать: застрял с известной поломкой или слишком долго молчит.
fn stranded(view: &View) -> Option<(ShipId, Node)> {
    view.harvesters().filter(|ship| !ship.home).find_map(|ship| {
        let rescued = view.harvesters().any(|other| {
            matches!(&other.report.task, Some(task) if matches!(task.order, Order::Rescue { ship: id, .. } if id == ship.id))
        });
        let part = if ship.in_touch && ship.report.broken.contains(&Node::Engine) {
            Node::Engine
        } else if !ship.in_touch && view.time - ship.report.time > 45 * DAY {
            Node::Transmitter
        } else {
            return None;
        };
        (!rescued && view.module().report.parts.count(part) > 0).then_some((ship.id, part))
    })
}
