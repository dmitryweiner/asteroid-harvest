//! Сценарии: несколько правил сразу, как в настоящей игре.

mod living;
mod trade;
mod trips;
mod trouble;

use crate::*;

pub const ME: ProspectorId = ProspectorId(0);
pub const MODULE: usize = 0;
pub const YOLO: usize = 1;

/// Мир с одним старателем и двумя кораблями: модуль и YOLO812.
pub fn world() -> World {
    World::new(812)
}

/// Крутит время, пока не случится нужная новость. Возвращает все новости до неё включительно.
pub fn run_until(world: &mut World, days: i64, wanted: impl Fn(&News) -> bool) -> Vec<Event> {
    let mut events = world.take_events();
    if events.iter().any(|event| wanted(&event.news)) {
        return events;
    }
    for _ in 0..days * DAY {
        world.tick();
        let fresh = world.take_events();
        let found = fresh.iter().any(|event| wanted(&event.news));
        events.extend(fresh);
        if found {
            return events;
        }
    }
    panic!("за {days} сут не дождались, было: {events:#?}");
}

pub fn run_days(world: &mut World, days: i64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..days * DAY {
        world.tick();
        events.extend(world.take_events());
    }
    events
}

pub fn order(world: &mut World, ship: usize, order: Order, repeat: bool) {
    let ship = world.ships[ship].id;
    world.execute(ME, Command::Order { ship, order, repeat }).unwrap();
}

/// Железо-никелевый астероид неподалёку от дома.
pub fn metal_rock(world: &World) -> RockId {
    assert_eq!(world.rocks[1].kind, RockKind::Metal);
    world.rocks[1].id
}

pub fn home_rock(world: &World) -> RockId {
    world.rocks[0].id
}

/// Полные склады, чтобы в тесте не думать о горючем.
pub fn fill_store(world: &mut World) {
    world.ships[MODULE].hold[Good::Methane] = Mass::tons(200);
    world.ships[MODULE].hold[Good::Oxygen] = Mass::tons(801);
}
