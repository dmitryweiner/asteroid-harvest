//! Боты, которые играют вместо человека. Пользуются только тем, что доступно игроку: представлением и командами.
// Модуль подключают тест и два примера, и каждому нужна только часть.
#![allow(dead_code)]

use world::balance::{FIRST_MONEY, HARVESTER_PRICE, PART_PRICE, engine_price};
use world::*;

pub const ME: ProspectorId = ProspectorId(0);
/// Бот смотрит на пульт раз в шесть часов.
const LOOK_EVERY: Time = 6 * HOUR;

#[derive(Debug)]
pub struct Outcome {
    pub alive: bool,
    /// Погиб в бою с пиратами.
    pub killed: bool,
    pub raids: usize,
    pub days: i64,
    pub earned: i64,
    pub trips: usize,
    pub breakdowns: usize,
}

/// Кто играет: называет себя и раз в шесть часов отдаёт команды.
pub fn play(seed: u64, days: i64, act: impl FnMut(&mut World, &View)) -> Outcome {
    play_in(World::new(seed), days, act, |_| {})
}

/// То же в готовом мире. Каждую новость ещё и слышит `hear`.
pub fn play_in(
    mut world: World,
    days: i64,
    mut act: impl FnMut(&mut World, &View),
    mut hear: impl FnMut(&Event),
) -> Outcome {
    let mut outcome =
        Outcome { alive: true, killed: false, raids: 0, days, earned: 0, trips: 0, breakdowns: 0 };
    while world.time() < days * DAY {
        let view = world.view(ME);
        if !view.alive {
            outcome.alive = false;
            outcome.killed = view.killed;
            outcome.days = world.time() / DAY;
            break;
        }
        act(&mut world, &view);
        for _ in 0..LOOK_EVERY {
            world.tick();
        }
        for event in world.take_events() {
            hear(&event);
            match event.news {
                News::Sold { .. } => outcome.trips += 1,
                News::Broken { .. } => outcome.breakdowns += 1,
                News::StrangerBrakes { .. } | News::Ambushed { .. } => outcome.raids += 1,
                _ => {}
            }
        }
    }
    let view = world.view(ME);
    // Купленные комбайны считаем вложенными деньгами, а запчасти – расходами.
    outcome.earned = view.money - FIRST_MONEY + HARVESTER_PRICE * (view.harvesters().count() as i64 - 1);
    outcome
}

fn send(world: &mut World, command: Command) -> bool {
    world.execute(ME, command).is_ok()
}

/// Гоняет комбайн, пока есть горючее, а о воде не думает.
pub fn lazy(world: &mut World, view: &View) {
    let ship = &view.ships[1];
    if ship.report.task.is_none() && ship.home {
        let brim = Mass::tons(100);
        send(world, Command::Refuel { ship: ship.id, mass: brim });
    }
}

/// Разумный бот: держит запас воды, делает горючее, чинит и возит на Цереру `goal`.
pub struct Sensible {
    pub goal: Good,
    /// Какой двигатель он ставит комбайнам, как только хватает денег.
    pub drive: Drive,
}

impl Sensible {
    pub fn act(&mut self, world: &mut World, view: &View) {
        self.run_module(world, view);
        self.run_telescope(world, view);
        let newcomer = if self.drive == Drive::Ion { Purchase::IonHarvester } else { Purchase::Harvester };
        let price = newcomer.cost().expect("комбайны продают");
        if view.money > price + 30_000 && view.harvesters().count() < 3 {
            send(world, Command::Buy(newcomer));
        }
        for ship in view.harvesters() {
            // Каждый раз смотрим заново: предыдущий комбайн уже что-то взял со склада.
            let view = world.view(ME);
            self.run_harvester(world, &view, ship.id);
        }
    }

    fn run_module(&self, world: &mut World, view: &View) {
        let hold = &view.module().report.hold;
        // Кто летает на воде, тому горючее ни к чему.
        let needed = self.goal == Good::Methane || view.harvesters().any(|ship| !ship.drive.burns_water());
        let both = needed && !hold[Good::Water].is_zero() && !hold[Good::Hydrocarbons].is_zero();
        let mode = if both { Processor::Fuel } else { Processor::Off };
        if view.base.processor != mode {
            send(world, Command::SetProcessor(mode));
        }
        for ship in view.ships.iter().filter(|ship| ship.home) {
            for node in Node::ALL {
                let spare = view.module().report.parts.count(node) > 0;
                let worn = ship.report.broken.contains(&node) || ship.report.wear[node as usize] > 60;
                if spare && worn {
                    send(world, Command::Repair { ship: ship.id, node });
                }
            }
        }
        if view.base.slugs <= 6 {
            send(world, Command::CastSlugs);
        }
        // Без железа не отлить болванок и не напечатать запчасть.
        let iron = hold[Good::Iron] + view.warehouse.goods[Good::Iron];
        if iron < Mass::kg(50) && view.money > 10_000 {
            send(world, Command::Buy(Purchase::Good(Good::Iron, Mass::tons(1))));
        }
        if let Some(node) = self.wanted_part(view) {
            send(world, Command::Print(node));
        }
    }

    /// Чего нет ни на складе, ни в заказе: сначала сломанное, потом то, без чего нельзя.
    fn wanted_part(&self, view: &View) -> Option<Node> {
        let printing = view.base.printing.as_ref().map(|printing| printing.node);
        let have = |node: Node| {
            view.module().report.parts.count(node) + view.warehouse.parts.count(node) > 0
                || view
                    .ships
                    .iter()
                    .any(|ship| ship.id != view.module().id && ship.report.parts.count(node) > 0)
                || printing == Some(node)
        };
        let broken = view.ships.iter().flat_map(|ship| ship.report.broken.iter().copied());
        broken
            .chain([Node::Engine, Node::Drill, Node::Transmitter, Node::Panels, Node::Processor])
            .find(|node| !have(*node))
    }

    /// Железный камень, который ближе всех.
    fn metal<'a>(&self, view: &'a View) -> Option<&'a RockView> {
        let here = view.module().place;
        let metal = view.rocks.iter().filter(|rock| {
            let left = rock.chart.deposit.as_ref().is_none_or(|deposit| deposit[self.goal] > Mass::tons(5));
            rock.chart.kind == Some(RockKind::Metal) && left
        });
        metal.min_by_key(|rock| rock.place.distance(here))
    }

    fn run_telescope(&self, world: &mut World, view: &View) {
        if !matches!(self.goal, Good::Iron | Good::Nickel) || view.base.telescope.is_some() {
            return;
        }
        if let Some(rock) = self.metal(view) {
            if view.time - rock.chart.seen > 5 * DAY {
                send(world, Command::Observe(Look::Visible(rock.chart.rock)));
            }
            return;
        }
        let here = view.module().place;
        let mut unknown: Vec<&RockView> =
            view.rocks.iter().filter(|rock| rock.chart.kind.is_none()).collect();
        unknown.sort_by_key(|rock| rock.place.distance(here));
        let found = unknown
            .first()
            .is_some_and(|rock| send(world, Command::Observe(Look::Spectrum(rock.chart.rock))));
        if !found {
            send(world, Command::Observe(Look::Survey));
        }
    }

    /// Кого пора выручать: застрял с известной поломкой или слишком долго молчит.
    fn stranded(&self, view: &View) -> Option<(ShipId, Node)> {
        let mut away = view.harvesters().filter(|ship| !ship.home);
        away.find_map(|ship| {
            let rescued = view.harvesters().any(|other| {
                matches!(&other.report.task, Some(Task { order: Order::Rescue { ship: id, .. }, .. }) if *id == ship.id)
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

    fn run_harvester(&self, world: &mut World, view: &View, id: ShipId) {
        let ship = view.ship(id).expect("комбайн никуда не делся");
        if !ship.in_touch {
            return;
        }
        let Location::At(place) = &ship.report.location else { return };
        if ship.report.task.is_some() {
            return;
        }
        let order = |order| Command::Order { ship: ship.id, order, repeat: false, drive: None };
        let home = Order::Fly { to: Destination::Home };
        if !ship.home {
            if *place == Place::Ceres {
                if ship.drive != self.drive && view.money > engine_price(self.drive) + 10_000 {
                    send(world, Command::Refit { ship: id, drive: self.drive });
                }
                while world.view(ME).money > PART_PRICE + 4000
                    && let Some(node) = self.wanted_part(&world.view(ME))
                {
                    // Без связи не купить: иначе бот просил бы вечно.
                    if !send(world, Command::Buy(Purchase::Part(node))) {
                        break;
                    }
                }
            }
            let waiting = !world.view(ME).warehouse.is_empty();
            let back = if *place == Place::Ceres && waiting { Order::Collect } else { home };
            send(world, order(back));
            return;
        }
        if let Some((other, part)) = self.stranded(view)
            && other != id
        {
            let help = Order::Rescue { ship: other, part: Some(part), fuel: Mass::tons(6) };
            send(world, order(help));
            return;
        }
        // Без бура копать нечем: слетаем за новым.
        if ship.report.broken.contains(&Node::Drill) {
            if view.warehouse.parts.count(Node::Drill) == 0 {
                send(world, Command::Buy(Purchase::Part(Node::Drill)));
            }
            send(world, order(Order::Collect));
            return;
        }
        let hold = &view.module().report.hold;
        let Some(rock) = view.rocks.iter().find(|rock| rock.place.distance(view.module().place) < 1000)
        else {
            return;
        };
        let rock = rock.chart.rock;
        let mine = |good, tons, deliver| Order::Mine { rock, good, amount: Mass::tons(tons), deliver };
        if hold[Good::Water] < Mass::tons(10) {
            send(world, order(mine(Good::Water, 20, Depot::Home)));
            return;
        }
        let on_water = ship.drive.burns_water();
        if hold[Good::Hydrocarbons] < Mass::tons(2) && !on_water {
            send(world, order(mine(Good::Hydrocarbons, 5, Depot::Home)));
            return;
        }
        let trip = match self.goal {
            Good::Hydrocarbons | Good::Water => mine(self.goal, 20, Depot::Ceres),
            Good::Iron | Good::Nickel => match self.metal(view) {
                Some(rock) if view.time - rock.chart.seen < 6 * DAY => Order::Mine {
                    rock: rock.chart.rock,
                    good: self.goal,
                    amount: Mass::tons(20),
                    deliver: Depot::Ceres,
                },
                _ => return,
            },
            Good::Methane => Order::Haul { good: Good::Methane, amount: Mass::tons(8) },
            Good::Oxygen => return,
        };
        let Some(estimate) = world.estimate(ME, ship.id, &trip) else { return };
        let mut methane = if on_water { Mass::ZERO } else { estimate.from_home.part(1, 5) };
        if self.goal == Good::Methane {
            methane += Mass::tons(8);
        }
        if methane <= hold[Good::Methane] && estimate.breath_days > 90 {
            send(world, order(trip));
        } else if hold[Good::Water] < Mass::tons(60) {
            // Пока переработчик варит горючее, копаем ему впрок.
            send(world, order(mine(Good::Water, 20, Depot::Home)));
        } else if hold[Good::Hydrocarbons] < Mass::tons(12) {
            send(world, order(mine(Good::Hydrocarbons, 5, Depot::Home)));
        }
    }
}
