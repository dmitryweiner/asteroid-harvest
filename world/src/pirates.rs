//! Пираты: нападение на модуль, бой общими приказами и угон комбайнов.
//!
//! Корабли пиратов в мире не живут: их прилёт – это время, направление и решимость.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::command::Refusal;
use crate::dice::{BILLION, Dice};
use crate::goods::{Good, Node, Stock};
use crate::news::{Failure, News};
use crate::orders::{Destination, Order};
use crate::ships::{Place, ShipId, ShipKind};
use crate::units::{DAY, HOUR, MINUTE, Point, Time};
use crate::world::{ProspectorId, World};

/// Что противометеоритная система делает сама, пока старатель не смотрит.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Guard {
    #[default]
    Fire,
    /// Отдать груз, как только пираты начнут тормозить.
    Yield,
    /// Только доложить.
    Watch,
}

/// Приказ в бою.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Defence {
    /// Разрешить огонь по кораблю: система целится всерьёз.
    Confirm,
    Laser,
    Slug,
    Yield,
}

/// По какому поводу пираты выходят на связь.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Threat {
    /// Начали тормозить и требуют груз.
    Demand,
    /// Полчаса до абордажа.
    Hurry,
    /// В них впервые попали.
    Hurt,
    /// Режут люк.
    Hatch,
    Flee,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Stage {
    Coming,
    /// Режут люк.
    Boarding {
        until: Time,
    },
    /// Улетают, иногда с грузом.
    Leaving {
        since: Time,
        loot: Stock,
    },
}

/// Нападение на модуль.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Raid {
    /// Направление, откуда летят: точка, сдвинутая от модуля на любое расстояние.
    from: Point,
    arrive: Time,
    grit: i64,
    nerve: i64,
    /// Старатель о них знает.
    seen: bool,
    confirmed: bool,
    /// Старатель уже стрелял: теперь стреляют и они.
    resisted: bool,
    laser_ready: Time,
    gun_ready: Time,
    their_shot: Time,
    nodes_broken: i64,
    stage: Stage,
}

/// Нападение на комбайн вдали от дома.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Ambush {
    ship: ShipId,
    place: Place,
    until: Time,
}

/// Что о пиратах знает один старатель и что они знают о нём.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Danger {
    /// До этого времени не нападают. `None` – партия начата до появления пиратов.
    pub(crate) quiet_until: Option<Time>,
    /// Насколько старатель известен своим богатством, кр.
    fame: i64,
    pub(crate) raid: Option<Raid>,
    ambush: Option<Ambush>,
    pub(crate) killed: bool,
}

impl Danger {
    pub(crate) fn for_newcomer() -> Danger {
        Danger { quiet_until: Some(RAID_QUIET), ..Danger::default() }
    }

    /// Поселился сейчас, и какое-то время его не трогают.
    pub(crate) fn quiet_since(now: Time) -> Danger {
        Danger { quiet_until: Some(now + RAID_QUIET), ..Danger::default() }
    }

    /// О покупке термоядерного двигателя говорит весь Пояс.
    pub(crate) fn hear_of_fusion(&mut self) {
        self.fame += FUSION_FAME;
    }

    pub(crate) fn hear_of_sale(&mut self, money: i64) {
        self.fame += money;
    }
}

/// Нападение, каким его видит старатель.
#[derive(Clone, Debug, PartialEq)]
pub struct RaidView {
    pub distance: i64,
    pub arrive: Time,
    pub phase: RaidPhase,
    pub confirmed: bool,
    /// Когда оружие будет готово.
    pub laser_ready: Time,
    pub gun_ready: Time,
    /// Вероятность попасть, %. `None` – не достать.
    pub laser_chance: Option<i64>,
    pub slug_chance: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaidPhase {
    Coasting,
    Braking,
    Boarding { until: Time },
    Leaving { with_loot: bool },
}

/// Сколько корабль тормозит с крейсерской скорости.
const BRAKING: Time = CRUISE_SPEED * 1000 / THRUST_MM_S2;

/// Путь с постоянным ускорением за это время, м.
fn thrust_path(time: Time) -> i64 {
    THRUST_MM_S2 * time * time / 2000
}

impl Raid {
    /// Сколько им до модуля, м.
    fn distance(&self, now: Time) -> i64 {
        match self.stage {
            Stage::Coming => {
                let left = (self.arrive - now).max(0);
                thrust_path(left.min(BRAKING)) + CRUISE_SPEED * (left - BRAKING).max(0)
            }
            Stage::Boarding { .. } => 0,
            Stage::Leaving { since, .. } => thrust_path(now - since),
        }
    }

    /// Огонь не разрешали, и сам старатель ещё не стрелял.
    fn nobody_allowed(&self) -> bool {
        !self.confirmed && !self.resisted
    }

    /// Без разрешения система целится нехотя и попадает реже.
    fn aimed(&self, percent: i64) -> i64 {
        if self.confirmed { percent } else { percent * UNCONFIRMED / 100 }
    }

    fn laser_chance(&self, now: Time) -> Option<i64> {
        // В упор лазер не наводится: пираты стоят на самом модуле.
        let reach = self.distance(now) <= LASER_RANGE && !matches!(self.stage, Stage::Boarding { .. });
        reach.then(|| self.aimed(LASER_HIT))
    }

    fn slug_chance(&self, now: Time) -> Option<i64> {
        let distance = self.distance(now);
        (distance <= SLUG_RANGE).then(|| self.aimed(SLUG_HIT * cannot_dodge(distance) / 100))
    }

    fn view(&self, now: Time) -> RaidView {
        RaidView {
            distance: self.distance(now),
            arrive: self.arrive,
            phase: match &self.stage {
                Stage::Coming if self.arrive - now > BRAKING => RaidPhase::Coasting,
                Stage::Coming => RaidPhase::Braking,
                Stage::Boarding { until } => RaidPhase::Boarding { until: *until },
                Stage::Leaving { loot, .. } => RaidPhase::Leaving { with_loot: !loot.is_empty() },
            },
            confirmed: self.confirmed,
            laser_ready: self.laser_ready,
            gun_ready: self.gun_ready,
            laser_chance: self.laser_chance(now),
            slug_chance: self.slug_chance(now),
        }
    }
}

/// С какой вероятностью цель не успеет уйти от болванки, %.
fn cannot_dodge(distance: i64) -> i64 {
    let flight_ms = distance * 1000 / SLUG_SPEED;
    let dodge_mm = THRUST_MM_S2 * flight_ms * flight_ms / 2_000_000;
    if dodge_mm <= SHIP_HALF_SIZE_MM {
        100
    } else {
        100 * SHIP_HALF_SIZE_MM * SHIP_HALF_SIZE_MM / (dodge_mm * dodge_mm)
    }
}

/// Что пираты увезут: самое дорогое, сколько поместится. Кислород и воду не берут.
fn loot_of(stock: &Stock) -> Stock {
    let mut goods = [Good::Iron, Good::Nickel, Good::Hydrocarbons, Good::Methane];
    goods.sort_by_key(|good| -price(*good).sell);
    let mut room = PIRATE_HOLD;
    let mut loot = Stock::default();
    for good in goods {
        loot[good] = stock[good].min(room);
        room -= loot[good];
    }
    loot
}

fn worth(stock: &Stock) -> i64 {
    stock.iter().map(|(good, mass)| price(good).sell * mass.whole_kg() / 100).sum()
}

impl World {
    /// У пиратов свой генератор: без них остальной мир с тем же начальным числом шёл бы точно так же.
    fn pirate_dice(&mut self) -> &mut Dice {
        let seed = self.time as u64 ^ (self.rocks[0].id.0 as u64) << 32;
        self.pirate_dice.get_or_insert_with(|| Dice::new(seed))
    }

    pub(crate) fn pirate_luck(&mut self, percent: i64) -> bool {
        self.pirate_dice().between(0, 99) < percent
    }

    pub(crate) fn raid_view(&self, owner: ProspectorId) -> Option<RaidView> {
        let raid = self.prospectors[owner.0 as usize].danger.raid.as_ref()?;
        raid.seen.then(|| raid.view(self.time))
    }

    /// Где пираты сейчас, если радар их видит. Чёрная краска прячет их почти до самого торможения.
    pub(crate) fn raider_on_radar(&self, owner: ProspectorId) -> Option<Point> {
        let raid = self.prospectors[owner.0 as usize].danger.raid.as_ref()?;
        let away = raid.distance(self.time);
        let here = self.ship_position(self.module_index(owner));
        let whole = raid.from.distance(Point::default()).max(1) as i128;
        let along = |a: i64| (a as i128 * away as i128 / whole) as i64;
        (away <= RADAR_RANGE_BLACK)
            .then(|| Point::new(here.x + along(raid.from.x), here.y + along(raid.from.y)))
    }

    /// Одна секунда пиратской жизни.
    pub(crate) fn run_pirates(&mut self, who: usize) {
        if !self.prospectors[who].alive {
            return;
        }
        let owner = self.prospectors[who].id;
        let now = self.time;
        let danger = &mut self.prospectors[who].danger;
        // Партия начата до появления пиратов: дадим время подготовиться.
        let quiet_until = *danger.quiet_until.get_or_insert(now + RAID_NOTICE);
        if now == quiet_until - RAID_NOTICE {
            self.tell(owner, News::PirateNotice);
        }
        if now % DAY == 0 {
            let fame = &mut self.prospectors[who].danger.fame;
            *fame -= *fame / FAME_DAYS;
        }
        self.run_ambush(owner);
        if self.prospectors[who].danger.raid.is_some() {
            self.run_raid(owner);
        } else if now % HOUR == 0 && now >= quiet_until {
            self.maybe_attack(owner);
        }
    }

    // --- Когда нападают ---

    /// Насколько старатель заманчив, в сотых: 100 – обычное дело.
    fn temptation(&self, owner: ProspectorId) -> i64 {
        let store = &self.ships[self.module_index(owner)].hold;
        let wealth = worth(&loot_of(store)) + self.prospectors[owner.0 as usize].danger.fame;
        (wealth * 100 / USUAL_WEALTH).clamp(33, 300)
    }

    fn maybe_attack(&mut self, owner: ProspectorId) {
        let risk = BILLION / 100 * self.temptation(owner) * HOUR / (RAID_EVERY * DAY);
        if self.prospectors[owner.0 as usize].danger.ambush.is_some() || !self.pirate_dice().happens(risk) {
            return;
        }
        // Комбайн находят по радио, поэтому молчащих не трогают.
        let lonely: Vec<usize> = (0..self.ships.len())
            .filter(|index| {
                let ship = &self.ships[*index];
                ship.owner == owner
                    && ship.kind == ShipKind::Harvester
                    && matches!(ship.place(), Some(Place::Rock(_)))
                    && !self.is_home(*index)
                    && self.in_touch(*index)
            })
            .collect();
        if !lonely.is_empty() && self.pirate_dice().between(1, AMBUSH_ONE_IN) == 1 {
            let chosen = self.pirate_dice().between(0, lonely.len() as i64 - 1) as usize;
            return self.start_ambush(owner, lonely[chosen]);
        }
        let home = self.module_index(owner);
        if matches!(self.ships[home].place(), Some(Place::Rock(_) | Place::Void(_))) {
            let flight = self.pirate_dice().between(RAID_FLIGHT.0, RAID_FLIGHT.1);
            self.start_raid(owner, flight);
        }
    }

    /// Учебная тревога: пираты прилетят через столько секунд. Нужна тестам экрана и тому, кто его рисует,
    /// а в игре её никто не вызывает.
    pub fn rehearse_raid(&mut self, owner: ProspectorId, flight: Time) {
        self.start_raid(owner, flight);
    }

    pub(crate) fn start_raid(&mut self, owner: ProspectorId, flight: Time) {
        let grit = self.pirate_dice().between(PIRATE_GRIT.0, PIRATE_GRIT.1);
        let from = loop {
            let mut side = || self.pirate_dice().between(-1_000_000, 1_000_000);
            let from = Point::new(side(), side());
            if from.distance(Point::default()) > 100_000 {
                break from;
            }
        };
        self.prospectors[owner.0 as usize].danger.raid = Some(Raid {
            from,
            arrive: self.time + flight,
            grit,
            nerve: grit,
            seen: false,
            confirmed: false,
            resisted: false,
            laser_ready: 0,
            gun_ready: 0,
            their_shot: 0,
            nodes_broken: 0,
            stage: Stage::Coming,
        });
    }

    // --- Нападение на модуль ---

    fn raid(&mut self, owner: ProspectorId) -> Option<&mut Raid> {
        self.prospectors[owner.0 as usize].danger.raid.as_mut()
    }

    fn run_raid(&mut self, owner: ProspectorId) {
        let now = self.time;
        let home = self.module_index(owner);
        let has_power = self.ships[home].has_power();
        let guard = self.ships[home].base.as_ref().map(|base| base.guard).unwrap_or_default();
        let Some(raid) = self.raid(owner) else { return };
        let (seen, arrive, distance) = (raid.seen, raid.arrive, raid.distance(now));
        let stage = raid.stage.clone();
        if self.ships[home].place().is_none() {
            self.prospectors[owner.0 as usize].danger.raid = None;
            if seen {
                self.tell(owner, News::RaidOutrun);
            }
            return;
        }
        match stage {
            Stage::Coming => {
                if now >= arrive {
                    let until = now + BOARDING_TIME;
                    if let Some(raid) = self.raid(owner) {
                        raid.stage = Stage::Boarding { until };
                    }
                    self.tell(owner, News::Boarding { until });
                    self.tell_by_radio(owner, News::Threat(Threat::Hatch));
                    return;
                }
                let braking = arrive - now <= BRAKING;
                if !seen && !braking && has_power && distance <= RADAR_RANGE_BLACK {
                    self.see_raid(owner);
                    self.tell(owner, News::StrangerSeen { arrive });
                }
                if arrive - now == BRAKING {
                    // Факел видно и без радара.
                    self.see_raid(owner);
                    self.tell(owner, News::StrangerBrakes { arrive });
                    self.tell_by_radio(owner, News::Threat(Threat::Demand));
                    if guard == Guard::Yield {
                        self.yield_cargo(owner);
                        return;
                    }
                }
                if arrive - now == THREAT_AGAIN {
                    self.tell_by_radio(owner, News::Threat(Threat::Hurry));
                }
                if guard == Guard::Fire && has_power {
                    self.hold_fire(owner);
                }
            }
            Stage::Boarding { until } if now >= until => return self.finish_boarding(owner),
            Stage::Boarding { .. } => {}
            Stage::Leaving { .. } => {
                if distance > LASER_RANGE {
                    self.prospectors[owner.0 as usize].danger.raid = None;
                }
                return;
            }
        }
        if guard == Guard::Fire {
            self.fire_by_itself(owner, home);
        }
        self.pirates_fire(owner, home);
    }

    /// Знает ли корабль, что пираты летят к нему. Ионной тяги не хватит, чтобы от них уйти.
    pub(crate) fn is_hunted(&self, index: usize) -> bool {
        let ship = &self.ships[index];
        let danger = &self.prospectors[ship.owner.0 as usize].danger;
        match ship.kind {
            ShipKind::Module => danger
                .raid
                .as_ref()
                .is_some_and(|raid| raid.seen && !matches!(raid.stage, Stage::Leaving { .. })),
            ShipKind::Harvester => danger.ambush.as_ref().is_some_and(|ambush| ambush.ship == ship.id),
        }
    }

    fn see_raid(&mut self, owner: ProspectorId) {
        if let Some(raid) = self.raid(owner) {
            raid.seen = true;
        }
    }

    /// По людям стрелять запрещено, и пока стрелять рано, система об этом напоминает.
    fn hold_fire(&mut self, owner: ProspectorId) {
        let now = self.time;
        let Some(raid) = self.raid(owner) else { return };
        let step = HOLD_FIRE.iter().position(|left| raid.arrive - now == *left);
        if let Some(step) = step.filter(|_| raid.nobody_allowed()) {
            self.tell(owner, News::HoldingFire { step });
        }
    }

    /// Дежурный приказ: стрелять, когда есть надежда попасть. В упор сама система не стреляет: можно задеть себя.
    fn fire_by_itself(&mut self, owner: ProspectorId, home: usize) {
        let now = self.time;
        let Some(raid) = self.raid(owner) else { return };
        let unasked = raid.nobody_allowed();
        let laser = now >= raid.laser_ready && raid.laser_chance(now).is_some();
        let reach = if raid.confirmed { SLUG_RANGE_SURE } else { SLUG_RANGE_ALONE };
        let gun = now >= raid.gun_ready && raid.distance(now) <= reach && raid.stage == Stage::Coming;
        let ship = &self.ships[home];
        let laser = laser && ship.battery > ship.battery_capacity() / 5;
        let slugs = ship.base.as_ref().map_or(0, |base| base.slugs);
        let gun = gun && slugs > 0 && ship.battery > SLUG_ENERGY;
        if unasked && (laser || gun) {
            self.tell(owner, News::GaveUp);
        }
        if laser {
            let _ = self.fire_lasers(owner);
        }
        if gun {
            let _ = self.fire_slug(owner);
        }
    }

    pub(crate) fn defend(&mut self, owner: ProspectorId, what: Defence) -> Result<(), Refusal> {
        let now = self.time;
        let raid = self.raid(owner).filter(|raid| raid.seen).ok_or(Refusal::NoTarget)?;
        match what {
            Defence::Confirm => {
                raid.confirmed = true;
                self.tell(owner, News::TargetConfirmed);
                Ok(())
            }
            Defence::Laser if now < raid.laser_ready => Err(Refusal::NotReady),
            Defence::Slug if now < raid.gun_ready => Err(Refusal::NotReady),
            Defence::Laser => self.fire_lasers(owner),
            Defence::Slug => self.fire_slug(owner),
            Defence::Yield if matches!(raid.stage, Stage::Leaving { .. }) => Err(Refusal::NoTarget),
            Defence::Yield => {
                self.yield_cargo(owner);
                Ok(())
            }
        }
    }

    /// Залп модуля и всех комбайнов, которые стоят дома.
    fn fire_lasers(&mut self, owner: ProspectorId) -> Result<(), Refusal> {
        let now = self.time;
        let raid = self.raid(owner).ok_or(Refusal::NoTarget)?;
        let chance = raid.laser_chance(now).ok_or(Refusal::OutOfRange)?;
        let guns: Vec<usize> = (0..self.ships.len())
            .filter(|index| {
                let ship = &self.ships[*index];
                ship.owner == owner && self.is_home(*index) && ship.battery > LASER_ENERGY
            })
            .collect();
        if guns.is_empty() {
            return Err(Refusal::NoPower);
        }
        let mut hits = 0;
        for index in &guns {
            self.ships[*index].battery -= LASER_ENERGY;
            hits += i64::from(self.pirate_luck(chance));
        }
        self.tell(owner, News::Lasers { shots: guns.len() as i64, hits });
        if let Some(raid) = self.raid(owner) {
            raid.laser_ready = now + LASER_COOLING;
        }
        self.after_shot(owner, hits * LASER_FRIGHT);
        Ok(())
    }

    fn fire_slug(&mut self, owner: ProspectorId) -> Result<(), Refusal> {
        let now = self.time;
        let home = self.module_index(owner);
        let raid = self.raid(owner).ok_or(Refusal::NoTarget)?;
        let chance = raid.slug_chance(now).ok_or(Refusal::OutOfRange)?;
        let point_blank = matches!(raid.stage, Stage::Boarding { .. });
        let ship = &mut self.ships[home];
        let base = ship.base.as_mut().expect("у модуля есть хозяйство");
        if base.slugs == 0 {
            return Err(Refusal::NoSlugs);
        }
        if ship.battery <= SLUG_ENERGY {
            return Err(Refusal::NoPower);
        }
        base.slugs -= 1;
        ship.battery -= SLUG_ENERGY;
        let hit = self.pirate_luck(chance);
        self.tell(owner, News::Slug { hit });
        if let Some(raid) = self.raid(owner) {
            raid.gun_ready = now + GUN_RELOAD;
        }
        if point_blank
            && self.pirate_luck(OWN_NODE_RISK)
            && let Some(node) = self.break_random_node(home)
        {
            self.tell(owner, News::HitOurselves { node });
        }
        self.after_shot(owner, if hit { SLUG_FRIGHT } else { 0 });
        Ok(())
    }

    /// Что меняет выстрел: пираты теряют решимость, бросают груз, а изредка и сдаются.
    fn after_shot(&mut self, owner: ProspectorId, fright: i64) {
        let now = self.time;
        let home = self.module_index(owner);
        let Some(raid) = self.raid(owner) else { return };
        if !raid.resisted {
            raid.resisted = true;
            raid.their_shot = now + THEIR_RELOAD;
        }
        if let Stage::Leaving { loot, .. } = &mut raid.stage {
            let dropped = if fright > 0 { std::mem::take(loot) } else { Stock::default() };
            if fright > 0 && self.pirate_luck(CAPTURE_LUCK) {
                self.prospectors[owner.0 as usize].money += PIRATE_SHIP_PRICE;
                self.prospectors[owner.0 as usize].danger.raid = None;
                self.tell(owner, News::Captured { money: PIRATE_SHIP_PRICE });
            }
            if !dropped.is_empty() {
                self.ships[home].hold.add_all(dropped.clone());
                self.tell(owner, News::LootDropped { cargo: dropped });
            }
            if self.raid(owner).is_some() {
                self.pirates_hit(owner, home, THEIR_ANSWER);
            }
            return;
        }
        let first_hit = fright > 0 && raid.nerve == raid.grit;
        raid.nerve -= fright;
        if raid.nerve <= 0 {
            raid.stage = Stage::Leaving { since: now, loot: Stock::default() };
            self.tell(owner, News::RaidFled);
            self.tell_by_radio(owner, News::Threat(Threat::Flee));
        } else if first_hit {
            self.tell_by_radio(owner, News::Threat(Threat::Hurt));
        }
    }

    fn pirates_fire(&mut self, owner: ProspectorId, home: usize) {
        let now = self.time;
        let Some(raid) = self.raid(owner) else { return };
        let fights = !matches!(raid.stage, Stage::Leaving { .. });
        if raid.resisted && fights && now >= raid.their_shot {
            raid.their_shot = now + THEIR_RELOAD;
            self.pirates_hit(owner, home, THEIR_HIT);
        }
    }

    fn pirates_hit(&mut self, owner: ProspectorId, home: usize, percent: i64) {
        let spared = self.raid(owner).is_none_or(|raid| raid.nodes_broken >= THEIR_LIMIT);
        if spared || !self.pirate_luck(percent) {
            return;
        }
        if let Some(node) = self.break_random_node(home) {
            if let Some(raid) = self.raid(owner) {
                raid.nodes_broken += 1;
            }
            self.tell(owner, News::TheyHit { node });
        }
    }

    fn break_random_node(&mut self, index: usize) -> Option<Node> {
        let working: Vec<Node> =
            Node::ALL.into_iter().filter(|node| self.ships[index].works(*node)).collect();
        if working.is_empty() {
            return None;
        }
        let node = working[self.pirate_dice().between(0, working.len() as i64 - 1) as usize];
        self.ships[index].nodes[node as usize].broken = true;
        Some(node)
    }

    /// Люк прорезан.
    fn finish_boarding(&mut self, owner: ProspectorId) {
        let now = self.time;
        let Some(raid) = self.raid(owner) else { return };
        // Напуганные пираты осторожнее.
        let deadly = BOARDING_DEATH * raid.nerve / raid.grit;
        if self.pirate_luck(deadly) {
            let who = &mut self.prospectors[owner.0 as usize];
            who.alive = false;
            who.danger.killed = true;
            who.danger.raid = None;
            self.tell(owner, News::Killed);
            return;
        }
        let cargo = self.hand_over(owner);
        if let Some(raid) = self.raid(owner) {
            raid.stage = Stage::Leaving { since: now, loot: cargo.clone() };
        }
        self.tell(owner, News::Plundered { cargo });
    }

    /// Снимает со склада то, что достанется пиратам.
    fn hand_over(&mut self, owner: ProspectorId) -> Stock {
        let home = self.module_index(owner);
        let store = &mut self.ships[home].hold;
        let cargo = loot_of(store);
        for good in Good::ALL {
            store.take(good, cargo[good]);
        }
        cargo
    }

    fn yield_cargo(&mut self, owner: ProspectorId) {
        let cargo = self.hand_over(owner);
        let danger = &mut self.prospectors[owner.0 as usize].danger;
        danger.raid = None;
        // О том, что здесь не стреляют, узнают и другие.
        danger.fame += YIELD_FAME;
        self.tell(owner, News::Yielded { cargo });
    }

    /// Обзор неба закончен. Нет ли среди камней такого, которого там быть не должно.
    pub(crate) fn notice_cold_rock(&mut self, owner: ProspectorId) {
        let now = self.time;
        let Some(raid) = self.raid(owner) else { return };
        if !raid.seen && raid.distance(now) <= COLD_ROCK_RANGE {
            raid.seen = true;
            let arrive = raid.arrive;
            self.tell(owner, News::ColdRock { arrive });
        }
    }

    // --- Угон ---

    pub(crate) fn start_ambush(&mut self, owner: ProspectorId, index: usize) {
        let Some(place) = self.ships[index].place() else { return };
        let ship = self.ships[index].id;
        let ambush = Ambush { ship, place, until: self.time + BRAKING };
        self.prospectors[owner.0 as usize].danger.ambush = Some(ambush);
        self.report(index, News::Ambushed { ship });
    }

    fn run_ambush(&mut self, owner: ProspectorId) {
        let danger = &mut self.prospectors[owner.0 as usize].danger;
        if danger.ambush.as_ref().is_none_or(|ambush| ambush.until > self.time) {
            return;
        }
        let Some(Ambush { ship, place, .. }) = danger.ambush.take() else { return };
        let Some(index) = self.ship_index(ship) else { return };
        // Замолчал – потеряли его и пираты, и мы.
        if !self.in_touch(index) {
            return;
        }
        if self.ships[index].place() != Some(place) {
            return self.report(index, News::AmbushEscaped { ship });
        }
        let armed = self.ships[index].battery > AMBUSH_ENERGY;
        if armed {
            self.ships[index].battery -= AMBUSH_ENERGY;
        }
        if self.pirate_luck(if armed { REPEL_ARMED } else { REPEL_EMPTY }) {
            return self.report(index, News::AmbushRepelled { ship });
        }
        let fleet =
            self.ships.iter().filter(|one| one.owner == owner && one.kind == ShipKind::Harvester).count();
        if fleet > 1 && self.pirate_luck(STEAL_LUCK) {
            return self.steal(owner, index);
        }
        let cargo = std::mem::take(&mut self.ships[index].hold);
        self.report(index, News::Robbed { ship, cargo });
    }

    /// Комбайн уходит из мира насовсем. Всё, что на него ссылалось, надо отвязать.
    fn steal(&mut self, owner: ProspectorId, index: usize) {
        let stolen = self.ships.remove(index);
        let home = self.module_index(owner);
        if let Some(base) = &mut self.ships[home].base
            && base.telescope.as_ref().is_some_and(|watch| watch.look == crate::Look::Thermal(stolen.id))
        {
            base.telescope = None;
        }
        self.tell(owner, News::Stolen { name: stolen.name });
        for index in 0..self.ships.len() {
            let chases = self.ships[index].task.as_ref().is_some_and(|task| match task.order {
                Order::Rescue { ship, .. } | Order::Fly { to: Destination::Ship(ship) } => ship == stolen.id,
                _ => false,
            });
            if chases {
                self.fail(index, Failure::ShipNotFound);
            }
        }
    }

    // --- Болванки ---

    pub(crate) fn cast_slugs(&mut self, owner: ProspectorId) -> Result<(), Refusal> {
        let home = self.module_index(owner);
        let ship = &mut self.ships[home];
        let base = ship.base.as_mut().expect("у модуля есть хозяйство");
        if base.printing.is_some() || base.casting.is_some() {
            return Err(Refusal::Busy);
        }
        if ship.hold[Good::Iron] < CAST_IRON {
            return Err(Refusal::NoIron);
        }
        ship.hold.take(Good::Iron, CAST_IRON);
        base.casting = Some(CAST_TIME);
        Ok(())
    }

    /// Секунда литья.
    pub(crate) fn run_casting(&mut self, home: usize) {
        let owner = self.ships[home].owner;
        let Some(base) = &mut self.ships[home].base else { return };
        let Some(left) = &mut base.casting else { return };
        *left -= 1;
        if *left <= 0 {
            base.casting = None;
            base.slugs += CAST_SLUGS;
            self.tell(owner, News::Cast { slugs: CAST_SLUGS });
        }
    }
}

const _: () = assert!(RAID_FLIGHT.0 > BRAKING + HOUR, "подлёт должен начинаться раньше торможения");
const _: () =
    assert!(HOLD_FIRE[0] < BRAKING && THREAT_AGAIN < BRAKING, "сначала торможение, потом разговоры");
const _: () = assert!(BOARDING_TIME >= 5 * MINUTE);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Mass;

    #[test]
    fn slugs_hit_only_what_cannot_dodge() {
        assert_eq!([10_000, 17_000, 20_000, 30_000, 50_000].map(cannot_dodge), [100, 100, 56, 11, 1]);
    }

    #[test]
    fn braking_takes_an_hour_and_starts_far_away() {
        assert!((BRAKING - 55 * MINUTE).abs() < MINUTE);
        assert!((thrust_path(BRAKING) / 1000 - 1_667).abs() <= 1);
        // Чёрная краска прячет почти до самого факела.
        let warning = (RADAR_RANGE_BLACK - thrust_path(BRAKING)) / CRUISE_SPEED;
        assert!((4 * MINUTE..8 * MINUTE).contains(&warning), "{warning}");
    }

    #[test]
    fn pirates_take_the_dearest_and_leave_the_air() {
        let mut store = Stock::default();
        for good in Good::ALL {
            store[good] = Mass::tons(8);
        }
        let loot = loot_of(&store);
        assert_eq!(loot.total(), PIRATE_HOLD);
        assert_eq!((loot[Good::Nickel], loot[Good::Methane]), (Mass::tons(8), Mass::tons(8)));
        assert_eq!((loot[Good::Hydrocarbons], loot[Good::Iron]), (Mass::tons(4), Mass::ZERO));
        assert!(loot[Good::Oxygen].is_zero() && loot[Good::Water].is_zero());
    }
}
