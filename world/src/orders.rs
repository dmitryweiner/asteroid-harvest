//! Приказы: из каких шагов состоят, сколько горючего требуют и как выполняются.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::base::breath_days;
use crate::ceres::{Warehouse, cost_of, fuel_cents};
use crate::flight::{Drive, Flight, Leg, burn_to_arrive_with, flight, intercept};
use crate::goods::{Good, Node, Stock};
use crate::neighbours::Aid;
use crate::news::{Failure, News};
use crate::rocks::RockId;
use crate::ships::{Location, Place, ShipId, ShipKind};
use crate::units::{Mass, Point, Time};
use crate::world::{ProspectorId, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Destination {
    Ceres,
    /// Туда, где модуль стоит или куда летит.
    Home,
    Rock(RockId),
    /// Туда, где корабль в последний раз выходил на связь.
    Ship(ShipId),
    Point(Point),
    /// Туда, где модуль другого старателя.
    Prospector(ProspectorId),
}

/// Куда везти добычу.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Depot {
    Home,
    Ceres,
}

impl From<Depot> for Destination {
    fn from(depot: Depot) -> Destination {
        match depot {
            Depot::Home => Destination::Home,
            Depot::Ceres => Destination::Ceres,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Order {
    Fly {
        to: Destination,
    },
    Mine {
        rock: RockId,
        good: Good,
        amount: Mass,
        deliver: Depot,
    },
    /// Отвезти со склада модуля на Цереру и продать.
    Haul {
        good: Good,
        amount: Mass,
    },
    /// Привезти с Цереры то, что куплено.
    Collect,
    /// Привезти из этого только то, что выбрано.
    CollectSome(Warehouse),
    /// Выручить застрявшего: взять дома запчасть, слетать, починить, зарядить, отдать горючее и вернуться.
    Rescue {
        ship: ShipId,
        part: Option<Node>,
        fuel: Mass,
    },
    /// Отвезти соседу со своего склада: в долг или в счёт долга.
    Deliver {
        to: ProspectorId,
        aid: Aid,
        mass: Mass,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Go(Destination),
    Dig { good: Good, amount: Mass },
    Load { good: Good, amount: Mass },
    LoadPurchases,
    Unload,
    TakePart(Option<Node>),
    Help { ship: ShipId, part: Option<Node>, fuel: Mass },
    TakeAid { aid: Aid, mass: Mass },
    HandOver { to: ProspectorId, aid: Aid, mass: Mass },
}

impl Order {
    /// Что выбрано из заказа на Церере. `None` – брать всё.
    fn pick(&self) -> Option<&Warehouse> {
        match self {
            Order::CollectSome(pick) => Some(pick),
            _ => None,
        }
    }

    fn step(&self, number: usize) -> Option<Step> {
        let steps: [Option<Step>; 5] = match *self {
            Order::Fly { to } => [Some(Step::Go(to)), None, None, None, None],
            Order::Mine { rock, good, amount, deliver } => [
                Some(Step::Go(Destination::Rock(rock))),
                Some(Step::Dig { good, amount }),
                Some(Step::Go(deliver.into())),
                Some(Step::Unload),
                None,
            ],
            Order::Haul { good, amount } => [
                Some(Step::Go(Destination::Home)),
                Some(Step::Load { good, amount }),
                Some(Step::Go(Destination::Ceres)),
                Some(Step::Unload),
                None,
            ],
            Order::Collect | Order::CollectSome(_) => [
                Some(Step::Go(Destination::Ceres)),
                Some(Step::LoadPurchases),
                Some(Step::Go(Destination::Home)),
                Some(Step::Unload),
                None,
            ],
            Order::Rescue { ship, part, fuel } => [
                Some(Step::Go(Destination::Home)),
                Some(Step::TakePart(part)),
                Some(Step::Go(Destination::Ship(ship))),
                Some(Step::Help { ship, part, fuel }),
                Some(Step::Go(Destination::Home)),
            ],
            Order::Deliver { to, aid, mass } => [
                Some(Step::Go(Destination::Home)),
                Some(Step::TakeAid { aid, mass }),
                Some(Step::Go(Destination::Prospector(to))),
                Some(Step::HandOver { to, aid, mass }),
                Some(Step::Go(Destination::Home)),
            ],
        };
        steps.get(number).copied().flatten()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub order: Order,
    pub repeat: bool,
    /// На каком из двух двигателей лететь. `None` – на том, который работал последним.
    #[serde(default)]
    pub drive: Option<Drive>,
    pub(crate) step: usize,
}

impl Task {
    pub(crate) fn new(order: Order, repeat: bool) -> Task {
        Task { order, repeat, drive: None, step: 0 }
    }
}

/// Во что обойдётся приказ.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    /// Сколько продлится, если всё пойдёт по плану.
    pub duration: Time,
    /// Сколько горючего должно быть на борту при вылете, чтобы хватило и на обратный путь.
    pub fuel: Mass,
    /// Сколько хватило бы, если сначала разгрузить трюм.
    pub fuel_if_unloaded: Mass,
    /// Сколько из этого придётся долить из запасов модуля. Ноль, если комбайн не дома.
    pub from_home: Mass,
    /// На сколько суток дыхания хватит кислорода после вылета.
    pub breath_days: i64,
}

/// Один будущий перелёт: с каким грузом и куда. Перед вылетом комбайн `work` секунд работает на месте.
struct Hop {
    work: Time,
    /// Горючее, которое по прилёте отдадут застрявшему.
    gift: Mass,
    cargo: Mass,
    to: Place,
}

enum Progress {
    /// Шаг ещё идёт.
    Going,
    Finished,
    Failed(Failure),
}

impl World {
    pub(crate) fn is_digging(&self, index: usize) -> bool {
        let ship = &self.ships[index];
        ship.has_power()
            && matches!(ship.location, Location::At(_))
            && matches!(self.current_step(index), Some(Step::Dig { .. }))
    }

    fn current_step(&self, index: usize) -> Option<Step> {
        self.ships[index].task.as_ref().and_then(|task| task.order.step(task.step))
    }

    /// Секунда жизни корабля: прилететь, если пора, и продолжить приказ.
    pub(crate) fn run_ship(&mut self, index: usize) {
        if let Location::Flying(leg) = &self.ships[index].location {
            if self.time < leg.arrive {
                self.ships[index].wear_out(Node::Engine);
                return;
            }
            // С севшей батареей корабль всё равно прилетит: торможение автопилот ведёт сам. Это упрощение.
            let (place, aimed) = (leg.bound, leg.to);
            if let Place::Rock(id) = place {
                self.reach_rock(index, id, aimed);
            } else {
                self.ships[index].location = Location::At(place);
                self.report(index, News::Arrived { ship: self.ships[index].id, place });
            }
        }
        if !self.ships[index].has_power() || self.run_search(index) {
            return;
        }
        while let Some(step) = self.current_step(index) {
            match self.do_step(index, step) {
                Progress::Going => return,
                Progress::Finished => {
                    if self.finish_step(index) {
                        return;
                    }
                }
                Progress::Failed(why) => return self.fail(index, why),
            }
        }
    }

    /// Переходит к следующему шагу. Возвращает `true`, если шаги кончились.
    fn finish_step(&mut self, index: usize) -> bool {
        let ship = &mut self.ships[index];
        let id = ship.id;
        let Some(task) = &mut ship.task else { return true };
        task.step += 1;
        if task.order.step(task.step).is_some() {
            return false;
        }
        if task.repeat {
            task.step = 0;
            self.report(index, News::CycleDone { ship: id });
        } else {
            ship.task = None;
            let introduced = std::mem::take(&mut ship.stranger);
            self.report(
                index,
                if introduced { News::Introduced { ship: id } } else { News::Done { ship: id } },
            );
        }
        true
    }

    pub(crate) fn fail(&mut self, index: usize, why: Failure) {
        let id = self.ships[index].id;
        self.report(index, News::Failed { ship: id, why });
        self.stop_repeating(index);
        self.ships[index].task = None;
    }

    /// Нештатная ситуация: повторять задачу больше нельзя, но начатый круг корабль закончит.
    pub(crate) fn stop_repeating(&mut self, index: usize) {
        let ship = &mut self.ships[index];
        let id = ship.id;
        if let Some(task) = &mut ship.task
            && std::mem::take(&mut task.repeat)
        {
            self.report(index, News::RepeatStopped { ship: id });
        }
    }

    fn do_step(&mut self, index: usize, step: Step) -> Progress {
        let id = self.ships[index].id;
        match step {
            Step::Go(to) => self.go(index, to),
            Step::Dig { good, amount } => self.dig(index, good, amount),
            Step::Load { good, amount } => {
                let home = self.module_index(self.ships[index].owner);
                if !self.is_home(index) {
                    return Progress::Failed(Failure::NobodyHome);
                }
                let wanted = amount.min(self.ships[index].room());
                let mass = self.ships[home].hold.take(good, wanted);
                if mass.is_zero() {
                    return Progress::Failed(Failure::NothingToLoad);
                }
                self.ships[index].hold[good] += mass;
                self.report(index, News::Loaded { ship: id });
                Progress::Finished
            }
            Step::LoadPurchases => {
                let pick = self.ships[index].task.as_ref().and_then(|task| task.order.pick().cloned());
                if !self.load_purchases(index, pick.as_ref()) {
                    return Progress::Failed(Failure::NothingToLoad);
                }
                self.report(index, News::Loaded { ship: id });
                Progress::Finished
            }
            Step::Unload => self.unload(index),
            Step::TakePart(part) => {
                let home = self.module_index(self.ships[index].owner);
                match part {
                    None => Progress::Finished,
                    Some(_) if !self.is_home(index) => Progress::Failed(Failure::NobodyHome),
                    Some(node) if self.ships[home].parts.take(node) => {
                        self.ships[index].parts.add(node);
                        Progress::Finished
                    }
                    Some(_) => Progress::Failed(Failure::NoPart),
                }
            }
            Step::Help { ship, part, fuel } => {
                if self.help(index, ship, part, fuel) {
                    Progress::Finished
                } else {
                    Progress::Failed(Failure::ShipNotFound)
                }
            }
            Step::TakeAid { aid, mass } => {
                if !self.is_home(index) {
                    return Progress::Failed(Failure::NobodyHome);
                }
                let home = self.module_index(self.ships[index].owner);
                let wanted = mass.min(self.ships[index].room());
                let taken = aid.take(&mut self.ships[home].hold, wanted);
                if taken < Mass::kg(1) {
                    return Progress::Failed(Failure::NothingToLoad);
                }
                self.ships[index].hold.add_all(aid.portion(taken));
                self.report(index, News::Loaded { ship: id });
                Progress::Finished
            }
            Step::HandOver { to, aid, mass } => match self.hand_over_aid(index, to, aid, mass) {
                Some(mass) => {
                    self.report(index, News::AidGiven { ship: id, to, aid, mass });
                    Progress::Finished
                }
                None => Progress::Failed(Failure::NeighbourGone),
            },
        }
    }

    fn dig(&mut self, index: usize, good: Good, amount: Mass) -> Progress {
        let ship = &mut self.ships[index];
        let id = ship.id;
        if !ship.works(Node::Drill) {
            return Progress::Failed(Failure::BrokenDrill);
        }
        let Location::At(Place::Rock(rock)) = ship.location else {
            return Progress::Failed(Failure::NothingToMine);
        };
        let Some(rock) = self.rocks.iter_mut().find(|other| other.id == rock) else {
            return Progress::Failed(Failure::NothingToMine);
        };
        let wanted = (amount - ship.hold[good]).or_zero().min(ship.room());
        let dug = rock.deposit.take(good, wanted.min(drill_per_day(good).per_second_of_day()));
        ship.hold[good] += dug;
        let mass = ship.hold[good];
        if dug == wanted {
            self.report(index, News::Mined { ship: id, good, mass });
            return Progress::Finished;
        }
        if rock.deposit[good].is_zero() {
            if mass.is_zero() {
                return Progress::Failed(Failure::NothingToMine);
            }
            self.report(index, News::Exhausted { ship: id, good });
            self.stop_repeating(index);
            return Progress::Finished;
        }
        Progress::Going
    }

    /// Выгружает всё на склад модуля. `false` – комбайн не дома или выгружать нечего.
    pub(crate) fn unload_at_home(&mut self, index: usize) -> bool {
        self.is_home(index)
            && !self.ships[index].cargo_mass().is_zero()
            && matches!(self.unload(index), Progress::Finished)
    }

    fn unload(&mut self, index: usize) -> Progress {
        let id = self.ships[index].id;
        if self.ships[index].place() == Some(Place::Ceres) && !self.is_home(index) {
            for good in Good::ALL {
                self.sell(index, good, self.ships[index].hold[good]);
            }
            return Progress::Finished;
        }
        let home = self.module_index(self.ships[index].owner);
        if !self.is_home(index) {
            // Модуль ещё летит сюда же – подождём.
            let coming = Some(self.ships[home].bound()) == self.ships[index].place();
            return if coming { Progress::Going } else { Progress::Failed(Failure::NobodyHome) };
        }
        let cargo = std::mem::take(&mut self.ships[index].hold);
        let parts = std::mem::take(&mut self.ships[index].parts);
        self.ships[home].hold.add_all(cargo.clone());
        self.ships[home].parts.add_all(parts);
        self.report(index, News::Unloaded { ship: id, cargo });
        Progress::Finished
    }

    // --- Перелёт ---

    pub(crate) fn resolve(&self, owner: ProspectorId, to: Destination) -> Place {
        match to {
            Destination::Ceres => Place::Ceres,
            Destination::Home => self.ships[self.module_index(owner)].bound(),
            Destination::Rock(id) => Place::Rock(id),
            Destination::Ship(id) => match self.ship_index(id).map(|index| self.known(index).location) {
                Some(Location::At(place)) => place,
                Some(Location::Flying(leg)) => leg.bound,
                None => Place::Ceres,
            },
            Destination::Point(point) => Place::Void(point),
            Destination::Prospector(id) => self.ships[self.module_index(id)].bound(),
        }
    }

    /// Где старатель рассчитывает застать это место в указанное время.
    pub(crate) fn expected_position(&self, owner: ProspectorId, place: Place, time: Time) -> Point {
        match place {
            Place::Ceres => Point::CERES,
            Place::Void(point) => point,
            Place::Rock(id) => match self.rock(id).filter(|_| self.is_camp_of_another(owner, place)) {
                // Сосед сам сообщает, где стоит: каталог тут не нужен.
                Some(rock) => rock.position(time),
                None => self.chart(owner, id).map_or(Point::CERES, |chart| chart.expected(time)),
            },
        }
    }

    /// Стоит ли там или летит ли туда модуль другого старателя.
    fn is_camp_of_another(&self, owner: ProspectorId, place: Place) -> bool {
        self.prospectors
            .iter()
            .any(|who| who.id != owner && self.ships[self.module_index(who.id)].bound() == place)
    }

    fn go(&mut self, index: usize, to: Destination) -> Progress {
        let owner = self.ships[index].owner;
        let place = self.resolve(owner, to);
        if self.ships[index].place() == Some(place) {
            return Progress::Finished;
        }
        if let Some(drive) = self.ships[index].task.as_ref().and_then(|task| task.drive) {
            self.ships[index].use_drive(drive);
        }
        self.test_node(index, Node::Engine);
        if !self.ships[index].works(Node::Engine) {
            return Progress::Failed(Failure::BrokenEngine);
        }
        if self.ships[index].drive == Drive::Ion {
            if !self.ships[index].works(Node::Panels) {
                return Progress::Failed(Failure::BrokenPanels);
            }
            if self.is_hunted(index) {
                return Progress::Failed(Failure::TooSlowToFlee);
            }
        }
        let enough = match self.fill_tanks(index) {
            Ok(enough) => enough,
            Err(why) => return Progress::Failed(why),
        };
        // Последний взгляд на камень перед вылетом.
        self.note_rock(index);
        let from = self.ship_position(index);
        let ship = &self.ships[index];
        let (origin, drive) = (ship.place(), ship.drive);
        let (to, flight) = self.course(index, drive, ship.mass(), from, self.time, place);
        if let Err(why) = self.burn(index, flight.burn) {
            return Progress::Failed(why);
        }
        if !enough {
            self.report(index, News::LowReturnFuel { ship: self.ships[index].id });
        }
        // Вылет из дома старатель видит в иллюминатор, даже если передатчик молчит.
        let seen = self.in_touch(index);
        let arrive = self.time + flight.time;
        let leg = Leg {
            from,
            to,
            bound: place,
            depart: self.time,
            arrive,
            thrust: flight.thrust,
            burn: flight.burn,
            origin,
            brake: None,
        };
        self.ships[index].location = Location::Flying(leg);
        if seen {
            self.tell(owner, News::Departed { ship: self.ships[index].id, to: place, arrive });
            self.note(index);
        }
        Progress::Going
    }

    /// Курс на место, которое само движется: куда целиться и во что это обойдётся с массой `mass`.
    fn course(
        &self,
        index: usize,
        drive: Drive,
        mass: Mass,
        from: Point,
        leave: Time,
        place: Place,
    ) -> (Point, Flight) {
        let ship = &self.ships[index];
        let fly = |distance| flight(drive, ship.kind, mass, distance);
        let target = |time| self.expected_position(ship.owner, place, time);
        let (to, _) = intercept(from, leave, |distance| fly(distance).time, target);
        (to, fly(from.distance(to)))
    }

    /// Заправляется, если есть где. Возвращает, хватит ли и на обратный путь.
    fn fill_tanks(&mut self, index: usize) -> Result<bool, Failure> {
        if self.ships[index].kind == ShipKind::Module {
            return Ok(true);
        }
        let task = self.ships[index].task.clone().expect("без приказа никто никуда не летит");
        let need = self.fuel_for(index, &task, &self.ships[index].hold);
        let wanted = with_reserve(self.ships[index].drive, need);
        let lack = (wanted - self.ships[index].propellant).or_zero();
        if !lack.is_zero() {
            self.refuel(index, lack, task.repeat);
        }
        // Меньше килограмма – это погрешность округления, а не нехватка.
        let enough = need - self.ships[index].propellant < Mass::kg(1);
        if !enough && task.repeat {
            return Err(Failure::NoFuel);
        }
        Ok(enough)
    }

    /// Списывает горючее на перелёт или объясняет, почему его не хватает.
    fn burn(&mut self, index: usize, burn: Mass) -> Result<(), Failure> {
        let ship = &mut self.ships[index];
        if ship.kind == ShipKind::Module {
            return take_fuel(ship.drive, &mut ship.hold, burn).then_some(()).ok_or(Failure::NoFuel);
        }
        if ship.propellant < burn {
            let excess = self.excess_cargo(index);
            return Err(excess.map_or(Failure::NoFuel, |excess| Failure::Overloaded { excess }));
        }
        ship.propellant -= burn;
        Ok(())
    }

    /// Сколько воды нужно комбайну, чтобы без груза долететь домой и привезти ещё `left`. Уже с запасом.
    pub(crate) fn water_home(&self, index: usize, left: Mass) -> Mass {
        let ship = &self.ships[index];
        let home = self.resolve(ship.owner, Destination::Home);
        let empty = ship.dry_mass() + ship.parts.mass() + left;
        let from = self.ship_position(index);
        let drive = ship.thrifty_drive();
        let need = settle(|water| self.course(index, drive, empty + water, from, self.time, home).1.burn);
        with_reserve(drive, need) + Mass::kg(10)
    }

    /// Может ли комбайн залить в баки воду из собственного трюма.
    pub(crate) fn can_melt_cargo(&self, index: usize) -> bool {
        let ship = &self.ships[index];
        ship.drive.burns_water() && ship.place().is_some() && !ship.hold[Good::Water].is_zero()
    }

    /// Сколько груза выбросить, чтобы хватило горючего на перелёт. На метане расход зависит от массы, а не
    /// от расстояния, поэтому неважно, куда лететь. С водяным двигателем считаем дорогу домой. `None` – груз не мешает, не поможет и пустой трюм или горючее можно взять здесь.
    pub(crate) fn excess_cargo(&self, index: usize) -> Option<Mass> {
        let ship = &self.ships[index];
        let place = ship.place()?;
        if ship.kind == ShipKind::Module || place == Place::Ceres || self.is_home(index) {
            return None;
        }
        if ship.drive.burns_water() {
            return self.excess_for_water(index);
        }
        let liftable = ship.propellant.part(1000 + BURN_PER_MILLE, BURN_PER_MILLE);
        if ship.mass() <= liftable {
            return None;
        }
        // Килограмм сверху – запас на округление.
        let excess = ship.mass() - liftable + Mass::kg(1);
        (excess <= ship.hold.total()).then_some(excess)
    }

    /// То же для водяного двигателя. Воду из трюма не выбрасывают: она сама топливо.
    fn excess_for_water(&self, index: usize) -> Option<Mass> {
        let ship = &self.ships[index];
        let home = self.resolve(ship.owner, Destination::Home);
        let from = self.ship_position(index);
        let ready = ship.propellant + ship.hold[Good::Water];
        let flies = |thrown: i64| {
            let mass = ship.mass() - Mass::kg(thrown);
            self.course(index, ship.thrifty_drive(), mass, from, self.time, home).1.burn <= ready
        };
        let cargo = (ship.hold.total() - ship.hold[Good::Water]).whole_kg();
        if flies(0) || !flies(cargo) {
            return None;
        }
        let (mut few, mut enough) = (0, cargo);
        while enough - few > 1 {
            let middle = (few + enough) / 2;
            if flies(middle) { enough = middle } else { few = middle }
        }
        Some(Mass::kg(enough))
    }

    /// Выбрасывает груз, начиная с самого дешёвого. Возвращает выброшенное.
    pub(crate) fn throw_out(&mut self, index: usize, excess: Mass) -> Stock {
        let mut goods = Good::ALL;
        goods.sort_by_key(|good| price(*good).sell);
        let mut left = excess;
        let mut thrown = Stock::default();
        let fuel = self.ships[index].drive.burns_water().then_some(Good::Water);
        for good in goods.into_iter().filter(|good| Some(*good) != fuel) {
            let mass = self.ships[index].hold.take(good, left);
            thrown[good] = mass;
            left -= mass;
        }
        thrown
    }

    /// Доливает горючее там, где стоит комбайн: у модуля из запасов, на Церере за деньги, а воду – и из трюма.
    /// Берёт, сколько есть, а с `all_or_nothing` – или всё, или ничего. Возвращает, сколько долил.
    pub(crate) fn refuel(&mut self, index: usize, wanted: Mass, all_or_nothing: bool) -> Mass {
        let (owner, drive) = (self.ships[index].owner, self.ships[index].drive);
        let wanted =
            wanted.min((self.ships[index].upgrades.tank_capacity() - self.ships[index].propellant).or_zero());
        let (mass, paid) = if self.is_home(index) {
            let home = self.module_index(owner);
            let stock = &mut self.ships[home].hold;
            let mass = wanted.min(fuel_in(drive, stock));
            if all_or_nothing && mass < wanted {
                return Mass::ZERO;
            }
            take_fuel(drive, stock, mass);
            (mass, 0)
        } else if self.ships[index].place() == Some(Place::Ceres) {
            let cents = fuel_cents(drive);
            let money = &mut self.prospectors[owner.0 as usize].money;
            let affordable = Mass::kg(*money * 100 / cents);
            let mass = wanted.min(affordable);
            if all_or_nothing && mass < wanted {
                return Mass::ZERO;
            }
            let paid = cost_of(mass, cents);
            *money -= paid;
            (mass, paid)
        } else if self.can_melt_cargo(index) {
            let water = &self.ships[index].hold[Good::Water];
            if all_or_nothing && *water < wanted {
                return Mass::ZERO;
            }
            (self.ships[index].hold.take(Good::Water, wanted), 0)
        } else {
            return Mass::ZERO;
        };
        self.ships[index].propellant += mass;
        if mass >= Mass::kg(1) {
            self.report(index, News::Refueled { ship: self.ships[index].id, mass, paid });
        }
        mass
    }

    /// Горючее, с которым надо вылететь сейчас, чтобы долететь до следующей заправки.
    /// Если заправки в конце приказа нет, сюда входит и обратный путь домой.
    /// `hold` – с каким грузом в трюме считать.
    fn fuel_for(&self, index: usize, task: &Task, hold: &Stock) -> Mass {
        let ship = &self.ships[index];
        let drive = task.drive.unwrap_or(ship.drive);
        let depot = self.resolve(ship.owner, Destination::Home);
        let is_depot = |place: Place| place == Place::Ceres || place == depot;
        let (mut hops, _) = self.hops(index, task, hold);
        if let Some(first) = hops.iter().position(|hop| is_depot(hop.to)) {
            hops.truncate(first + 1);
        } else if let Some(last) = hops.last() {
            let cargo = last.cargo;
            hops.push(Hop { work: 0, gift: Mass::ZERO, cargo, to: depot });
        }
        if drive.burns_water() {
            // Расход зависит от расстояний, а они – от времени в пути. Поэтому прикидываем весь приказ.
            return settle(|water| self.simulate(index, drive, &hops, water).1);
        }
        let need = hops.iter().rev().fold(Mass::ZERO, |left, hop| {
            let left = left + hop.gift;
            left + burn_to_arrive_with(ship.dry_mass() + hop.cargo + left)
        });
        // Грамм сверху, чтобы округление не оставило комбайн у обочины.
        if hops.is_empty() { need } else { need + Mass::grams(1) }
    }

    /// Все перелёты, которые остались до конца приказа, и время работы после последнего из них.
    fn hops(&self, index: usize, task: &Task, hold: &Stock) -> (Vec<Hop>, Time) {
        let ship = &self.ships[index];
        let mut at = ship.bound();
        let mut cargo = hold.total() + ship.parts.mass();
        let mut work = 0;
        let mut hops = Vec::new();
        let mut number = task.step;
        while let Some(step) = task.order.step(number) {
            let room = (ship.upgrades.hold_capacity() - cargo).or_zero();
            match step {
                Step::Go(to) => {
                    let place = self.resolve(ship.owner, to);
                    if place != at {
                        let work = std::mem::take(&mut work);
                        hops.push(Hop { work, gift: Mass::ZERO, cargo, to: place });
                        at = place;
                    }
                }
                Step::Dig { good, amount } => {
                    let more = (amount - hold[good]).or_zero().min(room);
                    let per_second = drill_per_day(good).per_second_of_day();
                    if !per_second.is_zero() {
                        work += more.times(per_second);
                    }
                    cargo += more;
                }
                Step::Load { amount, .. } => cargo += amount.min(room),
                Step::LoadPurchases => {
                    let ready = &self.prospectors[ship.owner.0 as usize].warehouse;
                    let mass = task.order.pick().map_or(ready.mass(), |pick| ready.common(pick).mass());
                    cargo += mass.min(room);
                }
                Step::Unload => cargo = Mass::ZERO,
                Step::TakeAid { mass, .. } => cargo += mass.min(room),
                Step::HandOver { mass, .. } => cargo = (cargo - mass).or_zero(),
                Step::TakePart(part) => cargo += part.map_or(Mass::ZERO, |_| PART_MASS),
                Step::Help { part, fuel, .. } => {
                    cargo = (cargo - part.map_or(Mass::ZERO, |_| PART_MASS)).or_zero();
                    if let Some(hop) = hops.last_mut() {
                        hop.gift = fuel;
                    }
                }
            }
            number += 1;
        }
        (hops, work)
    }

    /// Мысленно пролетает все перелёты, вылетев с таким запасом в баках. Когда закончит и сколько уйдёт.
    fn simulate(&self, index: usize, drive: Drive, hops: &[Hop], fuel: Mass) -> (Time, Mass) {
        let ship = &self.ships[index];
        let mut place = Some(ship.bound());
        let (mut at, mut time) = match &ship.location {
            Location::At(_) => (self.ship_position(index), self.time),
            Location::Flying(leg) => (leg.to, leg.arrive),
        };
        let mut used = Mass::ZERO;
        for hop in hops {
            // Пока комбайн копает, камень вместе с ним дрейфует.
            let leave = time + hop.work;
            let from = place.map_or(at, |place| self.expected_position(ship.owner, place, leave));
            let mass = ship.dry_mass() + hop.cargo + (fuel - used).or_zero();
            let (to, flight) = self.course(index, drive, mass, from, leave, hop.to);
            (at, time) = (to, leave + flight.time);
            used += flight.burn + hop.gift;
            place = Some(hop.to);
        }
        (time, used)
    }

    /// Прикидывает приказ, ничего не меняя. Без связи с кораблём прикидывать нечего.
    pub fn estimate(&self, owner: ProspectorId, ship: ShipId, order: &Order) -> Option<Estimate> {
        let drive = self.ships[self.ship_index(ship)?].drive;
        self.estimate_on(owner, ship, order, drive)
    }

    /// То же, если лететь на этом двигателе.
    pub fn estimate_on(
        &self,
        owner: ProspectorId,
        ship: ShipId,
        order: &Order,
        drive: Drive,
    ) -> Option<Estimate> {
        let index = self.ship_index(ship)?;
        if self.ships[index].owner != owner || !self.in_touch(index) {
            return None;
        }
        let ship = &self.ships[index];
        let task = Task { drive: Some(drive), ..Task::new(order.clone(), false) };
        let (hops, work) = self.hops(index, &task, &ship.hold);
        let fuel = |hold: &Stock| match ship.kind {
            ShipKind::Harvester => with_reserve(drive, self.fuel_for(index, &task, hold)),
            ShipKind::Module => self.simulate(index, drive, &hops, Mass::ZERO).1,
        };
        let (fuel, fuel_if_unloaded) = (fuel(&ship.hold), fuel(&Stock::default()));
        let tanks = if ship.kind == ShipKind::Module { Mass::ZERO } else { fuel.max(ship.propellant) };
        let (time, _) = self.simulate(index, drive, &hops, tanks);
        let from_home = match ship.kind {
            ShipKind::Module => fuel,
            ShipKind::Harvester if self.is_home(index) => (fuel - ship.propellant).or_zero(),
            ShipKind::Harvester => Mass::ZERO,
        };
        let oxygen = self.ships[self.module_index(ship.owner)].hold[Good::Oxygen];
        let oxygen_burned = if drive.burns_water() {
            Mass::ZERO
        } else {
            from_home.part(PROPELLANT_PARTS - 1, PROPELLANT_PARTS)
        };
        let given = match order {
            Order::Deliver { aid, mass, .. } => aid.portion(*mass)[Good::Oxygen],
            _ => Mass::ZERO,
        };
        let breath_days = breath_days((oxygen - oxygen_burned - given).or_zero());
        Some(Estimate { duration: time - self.time + work, fuel, fuel_if_unloaded, from_home, breath_days })
    }
}

/// Сколько горючего можно смешать из запаса.
pub fn propellant_in(stock: &Stock) -> Mass {
    let by_methane = stock[Good::Methane].part(PROPELLANT_PARTS, 1);
    let by_oxygen = stock[Good::Oxygen].part(PROPELLANT_PARTS, PROPELLANT_PARTS - 1);
    by_methane.min(by_oxygen)
}

/// Сколько в запасе того, на чём летает такой двигатель.
pub fn fuel_in(drive: Drive, stock: &Stock) -> Mass {
    if drive.burns_water() { stock[Good::Water] } else { propellant_in(stock) }
}

/// Подбирает запас, которого хватит на расход, который сам от него зависит.
fn settle(burn: impl Fn(Mass) -> Mass) -> Mass {
    let mut fuel = Mass::ZERO;
    for _ in 0..60 {
        let next = burn(fuel);
        if (next - fuel).as_micrograms().abs() < Mass::grams(1).as_micrograms() {
            return next.max(fuel) + Mass::grams(1);
        }
        fuel = next;
    }
    fuel
}

/// Сколько залить, если рассчитали столько.
fn with_reserve(drive: Drive, need: Mass) -> Mass {
    if drive.burns_water() { need.part(100 + WATER_RESERVE, 100) } else { need }
}

/// Что модуль может выбросить со склада: всё, кроме горючего и воздуха.
pub const BALLAST: [Good; 4] = [Good::Hydrocarbons, Good::Water, Good::Iron, Good::Nickel];

/// Сколько модулю выбросить, чтобы горючего на таком складе хватило на перелёт. `None` – и так хватает
/// или не поможет даже это. Водяному двигателю проще долить воды, чем выбрасывать груз.
pub fn ballast_to_throw(drive: Drive, hold: &Stock, parts: Mass) -> Option<Mass> {
    if drive.burns_water() {
        return None;
    }
    let mass = MODULE_DRY + hold.total() + parts;
    let liftable = propellant_in(hold).part(1000 + BURN_PER_MILLE, BURN_PER_MILLE);
    if mass <= liftable {
        return None;
    }
    // Килограмм сверху – запас на округление.
    let excess = mass - liftable + Mass::kg(1);
    let ballast = BALLAST.iter().fold(Mass::ZERO, |sum, good| sum + hold[*good]);
    (excess <= ballast).then_some(excess)
}

/// Сколько горючего добавить на такой склад, чтобы модулю хватило на столько перелётов подряд.
/// С округлением вверх до 100 кг. Водяному двигателю важно расстояние, для него перелёт – это миллион километров.
pub fn fuel_to_add(drive: Drive, hold: &Stock, parts: Mass, flights: usize) -> Mass {
    let ready = fuel_in(drive, hold);
    let rest = MODULE_DRY + engine_mass(drive) + hold.total() + parts - ready;
    let need = (0..flights).fold(Mass::ZERO, |left, _| {
        left + if drive.burns_water() {
            settle(|water| flight(drive, ShipKind::Module, rest + left + water, USUAL_FLIGHT).burn)
        } else {
            burn_to_arrive_with(rest + left)
        }
    });
    let lack = (with_reserve(drive, need) - ready).or_zero();
    // Килограмм – запас на округление.
    if lack.is_zero() { lack } else { Mass::kg((lack.whole_kg() / 100 + 1) * 100) }
}

/// Возвращает в запас то, что было в баках.
pub(crate) fn pour_back(drive: Drive, stock: &mut Stock, mass: Mass) {
    if drive.burns_water() {
        stock[Good::Water] += mass;
    } else {
        let methane = mass.part(1, PROPELLANT_PARTS);
        stock[Good::Methane] += methane;
        stock[Good::Oxygen] += mass - methane;
    }
}

/// Забирает из запаса то, на чём летает такой двигатель, целиком или не трогает его.
pub(crate) fn take_fuel(drive: Drive, stock: &mut Stock, mass: Mass) -> bool {
    if !drive.burns_water() {
        return take_propellant(stock, mass);
    }
    let enough = stock[Good::Water] >= mass;
    if enough {
        stock.take(Good::Water, mass);
    }
    enough
}

fn take_propellant(stock: &mut Stock, mass: Mass) -> bool {
    let methane = mass.part(1, PROPELLANT_PARTS);
    let oxygen = mass - methane;
    // Кислорода может не хватить на микрограмм из-за округления.
    if stock[Good::Methane] < methane || stock[Good::Oxygen] + Mass::micrograms(PROPELLANT_PARTS) < oxygen {
        return false;
    }
    stock.take(Good::Methane, methane);
    stock.take(Good::Oxygen, oxygen);
    true
}
