//! Возврат с полпути: корабль тормозит, разгоняется обратно и снова тормозит, и на всё это нужно топливо.

use crate::balance::*;
use crate::command::Refusal;
use crate::flight::{Brake, Leg, intercept};
use crate::goods::{Good, Node, Stock};
use crate::news::News;
use crate::orders::{fuel_in, pour_back, take_fuel};
use crate::ships::{Location, Place, Ship, ShipId, ShipKind};
use crate::units::{Mass, Point, Time};
use crate::world::{ProspectorId, World};

/// Во что обойдётся возврат, если повернуть сейчас.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnBack {
    /// До какого времени ещё можно передумать.
    pub until: Time,
    /// Когда корабль будет там, откуда вылетел.
    pub arrive: Time,
    /// Сколько топлива уйдёт.
    pub fuel: Mass,
}

/// Расчёт разворота. Скорости в мм/с, ускорение в мкм/с²: у ионного двигателя оно совсем маленькое.
struct Turn {
    origin: Place,
    /// Где корабль остановится и когда.
    far: Point,
    stop: Time,
    accel: i64,
    /// С какой скоростью полетит обратно.
    speed: i64,
    /// Топливо из списанного при вылете, которое ещё не сожжено.
    unspent: Mass,
    need: Mass,
}

/// Сколько сгорит, чтобы изменить скорость на `dv` мм/с: `m·(1 - exp(-dv/v))`, ряд в миллиардных долях.
fn burnt(mass: Mass, dv: i64, exhaust: i64) -> Mass {
    const ONE: i128 = 1_000_000_000;
    let x = dv as i128 * ONE / (exhaust as i128 * 1000);
    let (mut term, mut sum) = (ONE, 0);
    for number in 1..12 {
        term = term * x / ONE / number;
        sum += if number % 2 == 1 { term } else { -term };
    }
    mass.part(sum as i64, ONE as i64)
}

/// Разгон, прямая и торможение на расстояние `distance` м: сколько лететь и сколько разгоняться.
fn hop(distance: i64, accel: i64, speed: i64) -> (Time, Time) {
    let speed = speed.min(highest_speed(distance, accel)).max(1);
    let thrust = speed * 1000 / accel.max(1);
    (distance * 1000 / speed + thrust, thrust)
}

/// До какой скорости корабль успеет разогнаться, если на середине пути начнёт тормозить: `√(a·D)`.
fn highest_speed(distance: i64, accel: i64) -> i64 {
    (distance as i128 * accel as i128).isqrt() as i64
}

/// На чём корабль может вернуться: модулю ещё и дышать.
fn spare_fuel(ship: &Ship) -> Mass {
    if ship.kind == ShipKind::Harvester {
        return ship.propellant;
    }
    let mut hold: Stock = ship.hold.clone();
    if !ship.drive.burns_water() {
        hold.take(Good::Oxygen, BREATH_PER_DAY.part(RETURN_BREATH_DAYS, 1));
    }
    fuel_in(ship.drive, &hold)
}

impl World {
    /// Можно ли повернуть в это время и как. `None` – поздно или топлива не хватит.
    fn turn(&self, ship: &Ship, leg: &Leg, now: Time) -> Option<Turn> {
        let origin = leg.origin?;
        let whole = leg.arrive - leg.depart;
        let passed = now - leg.depart;
        if passed < 0 || passed * 2 > whole || whole < 2 || !ship.works(Node::Engine) {
            return None;
        }
        let distance = leg.from.distance(leg.to);
        let thrust = leg.thrust.clamp(1, whole / 2);
        let cruise = distance * 1000 / (whole - thrust);
        let accel = (cruise * 1000 / thrust).max(1);
        // Тормозить столько же, сколько уже разгонялись.
        let burning = passed.min(thrust);
        let speed = cruise * burning / thrust;
        let here = leg.from.distance(leg.position(now));
        let turning = here + speed * burning / 2000;
        let along = |a: i64, b: i64| a + ((b - a) as i128 * turning as i128 / distance.max(1) as i128) as i64;
        let far = Point::new(along(leg.from.x, leg.to.x), along(leg.from.y, leg.to.y));

        let exhaust = exhaust(ship.drive);
        let spent = burnt(ship.mass() + leg.burn, speed, exhaust).min(leg.burn);
        let unspent = leg.burn - spent;
        let (mass, fuel) = (ship.mass() + unspent, spare_fuel(ship) + unspent);
        let need = |back: i64| burnt(mass, speed + 2 * back, exhaust);
        let full = highest_speed(turning, accel).min(cruise_speed(ship.drive) * 1000);
        let (mut enough, mut much) = (full / SLOWEST_RETURN, full);
        if need(enough) > fuel {
            return None;
        }
        if need(much) <= fuel {
            enough = much;
        }
        while much - enough > 1 {
            let middle = (enough + much) / 2;
            if need(middle) <= fuel { enough = middle } else { much = middle }
        }
        Some(Turn { origin, far, stop: now + burning, accel, speed: enough, unspent, need: need(enough) })
    }

    /// Обратный путь после разворота.
    fn way_back(&self, ship: &Ship, turn: &Turn, now: Time, here: Point) -> Leg {
        let travel = |distance| hop(distance, turn.accel, turn.speed).0;
        let target = |time| self.expected_position(ship.owner, turn.origin, time);
        let (to, arrive) = intercept(turn.far, turn.stop, travel, target);
        Leg {
            from: turn.far,
            to,
            bound: turn.origin,
            depart: turn.stop,
            arrive,
            thrust: hop(turn.far.distance(to), turn.accel, turn.speed).1,
            burn: Mass::ZERO,
            origin: None,
            brake: Some(Brake { from: here, since: now }),
        }
    }

    /// Может ли корабль повернуть назад прямо сейчас. Без связи с ним не узнать.
    pub fn turn_back(&self, owner: ProspectorId, ship: ShipId) -> Option<TurnBack> {
        let index = self.ship_index(ship)?;
        let ship = &self.ships[index];
        let Location::Flying(leg) = &ship.location else { return None };
        if ship.owner != owner || !self.in_touch(index) {
            return None;
        }
        let turn = self.turn(ship, leg, self.time)?;
        let arrive = self.way_back(ship, &turn, self.time, leg.position(self.time)).arrive;
        // Чем дольше думать, тем больше нужно топлива, поэтому последний миг ищем делением пополам.
        let (mut until, mut late) = (self.time, leg.depart + (leg.arrive - leg.depart) / 2 + 1);
        while late - until > 1 {
            let middle = (until + late) / 2;
            if self.turn(ship, leg, middle).is_some() { until = middle } else { late = middle }
        }
        Some(TurnBack { until, arrive, fuel: turn.need })
    }

    pub(crate) fn turn_ship(&mut self, index: usize) -> Result<(), Refusal> {
        if !self.in_touch(index) {
            return Err(Refusal::NoRadio);
        }
        let ship = &self.ships[index];
        let Location::Flying(leg) = &ship.location else { return Err(Refusal::NoWayBack) };
        let turn = self.turn(ship, leg, self.time).ok_or(Refusal::NoWayBack)?;
        let back = self.way_back(ship, &turn, self.time, leg.position(self.time));
        let (to, arrive) = (back.bound, back.arrive);
        let ship = &mut self.ships[index];
        let (drive, module) = (ship.drive, ship.kind == ShipKind::Module);
        // Списанное при вылете возвращаем, а разворот и дорогу назад списываем.
        if module {
            pour_back(drive, &mut ship.hold, turn.unspent);
            take_fuel(drive, &mut ship.hold, turn.need);
        } else {
            ship.propellant = (ship.propellant + turn.unspent - turn.need).or_zero();
        }
        ship.location = Location::Flying(back);
        ship.task = None;
        let id = ship.id;
        self.report(index, News::TurnedBack { ship: id, to, arrive });
        self.note(index);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burnt_follows_tsiolkovsky() {
        for (dv, exhaust) in [(1_000_000, 3_700), (3_000_000, 3_700), (15_000_000, 50_000), (100, 30_000)] {
            let expected = 1e6 * (1.0 - (-dv as f64 / 1000.0 / exhaust as f64).exp());
            let found = burnt(Mass::tons(1000), dv, exhaust).whole_kg() as f64;
            assert!((found - expected).abs() <= 2.0, "{found} {expected}");
        }
        // И сходится с расходом на обычный перелёт.
        let usual = Mass::tons(1000).part(BURN_PER_MILLE, 1000 + BURN_PER_MILLE);
        assert!((burnt(Mass::tons(1000), 2_000_000, 3_700) - usual).whole_kg().abs() < 200);
    }

    #[test]
    fn hop_agrees_with_an_ordinary_flight() {
        for km in [100, 3_000, 500_000] {
            let (time, _) = hop(km * 1000, THRUST_MM_S2 * 1000, CRUISE_SPEED * 1000);
            assert!((time - crate::flight::travel_time(km * 1000)).abs() <= 3, "{km}");
        }
    }
}
