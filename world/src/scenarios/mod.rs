//! Сценарии: несколько правил сразу, как в настоящей игре.

mod engines;
mod fitting;
mod help;
mod knowledge;
mod living;
mod neighbourhood;
mod piracy;
mod trade;
mod trips;
mod trouble;
mod turning;

use crate::*;

pub const ME: ProspectorId = ProspectorId(0);
pub const MODULE: usize = 0;
pub const YOLO: usize = 1;

/// Мир с одним старателем и двумя кораблями: модуль и YOLO812. Каталог точный, чтобы не отвлекаться на поиски.
pub fn world() -> World {
    let mut world = World::new(812);
    // Пираты – только в своих сценариях.
    world.prospectors[0].danger.quiet_until = Some(i64::MAX);
    for chart in &mut world.prospectors[0].charts {
        let rock = world.rocks.iter().find(|rock| rock.id == chart.rock).unwrap();
        (chart.place, chart.drift, chart.drift_error) = (rock.position(chart.seen), rock.drift_mm_s(), 0);
    }
    world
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
    world.execute(ME, Command::Order { ship, order, repeat, drive: None }).unwrap();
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
