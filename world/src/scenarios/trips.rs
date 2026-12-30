use super::*;
use crate::balance::*;
use crate::flight::burn_to_arrive_with;

#[test]
fn harvester_brings_nickel_to_ceres_in_the_estimated_time() {
    let mut world = world();
    fill_store(&mut world);
    let nickel = Mass::tons(5);
    let job =
        Order::Mine { rock: metal_rock(&world), good: Good::Nickel, amount: nickel, deliver: Depot::Ceres };
    let estimate = world.estimate(ME, world.ships[YOLO].id, &job).unwrap();
    let before = world.prospectors[0].money;

    order(&mut world, YOLO, job, false);
    run_until(&mut world, 60, |news| matches!(news, News::Done { .. }));

    assert_eq!(world.prospectors[0].money - before, 5000 * price(Good::Nickel).sell / 100);
    let missed = (world.time - estimate.duration).abs();
    assert!(missed < HOUR, "обещал {}, вышло {}", estimate.duration, world.time);
    // Туда меньше 8 суток, копать 12,5, на Цереру около 12.
    assert!((25 * DAY..35 * DAY).contains(&world.time), "{}", world.time / DAY);
    assert_eq!(world.ships[YOLO].place(), Some(Place::Ceres));
}

#[test]
fn departure_burns_fuel_from_the_store_and_leaves_enough_for_the_way_back() {
    let mut world = world();
    fill_store(&mut world);
    let before = world.ships[MODULE].hold.clone();
    let job = Order::Mine {
        rock: metal_rock(&world),
        good: Good::Iron,
        amount: Mass::tons(20),
        deliver: Depot::Home,
    };
    order(&mut world, YOLO, job, false);
    run_until(&mut world, 1, |news| matches!(news, News::Departed { .. }));

    let back = burn_to_arrive_with(Mass::tons(28));
    let there = burn_to_arrive_with(Mass::tons(8) + back);
    let taken = before.total() - world.ships[MODULE].hold.total();
    assert_eq!((taken - there - back).whole_kg(), 0);
    assert_eq!((world.ships[YOLO].propellant - back).whole_kg(), 0);
    // Метана ровно пятая часть.
    let methane = before[Good::Methane] - world.ships[MODULE].hold[Good::Methane];
    assert_eq!((methane.part(5, 1) - taken).whole_kg(), 0);

    run_until(&mut world, 30, |news| matches!(news, News::Done { .. }));
    assert_eq!(world.ships[MODULE].hold[Good::Iron] - before[Good::Iron], Mass::tons(20));
    assert!(world.ships[YOLO].propellant < Mass::kg(1));
}

#[test]
fn harvester_without_fuel_stays() {
    let mut world = world();
    world.ships[MODULE].hold = Stock::default();
    order(&mut world, YOLO, Order::Fly { to: Destination::Ceres }, false);
    run_until(&mut world, 1, |news| matches!(news, News::Failed { why: Failure::NoFuel, .. }));
    assert_eq!(world.ships[YOLO].place(), Some(Place::Rock(home_rock(&world))));
    assert_eq!(world.ships[YOLO].task, None);
}

#[test]
fn harvester_warns_when_there_is_no_fuel_for_the_way_back() {
    let mut world = world();
    let store = &mut world.ships[MODULE].hold;
    store[Good::Methane] = Mass::tons(2);
    store[Good::Oxygen] = Mass::tons(8);
    let to = Destination::Rock(metal_rock(&world));
    order(&mut world, YOLO, Order::Fly { to }, false);
    let events = run_until(&mut world, 1, |news| matches!(news, News::Departed { .. }));
    assert!(events.iter().any(|event| matches!(event.news, News::LowReturnFuel { .. })), "{events:?}");
}

#[test]
fn harvester_catches_the_drifting_rock() {
    let mut world = world();
    fill_store(&mut world);
    let rock = metal_rock(&world);
    order(&mut world, YOLO, Order::Fly { to: Destination::Rock(rock) }, false);
    run_until(&mut world, 1, |news| matches!(news, News::Departed { .. }));
    let Location::Flying(leg) = world.ships[YOLO].location.clone() else {
        panic!("должен лететь")
    };
    run_until(&mut world, 20, |news| matches!(news, News::Arrived { .. }));
    assert_eq!(world.time, leg.arrive);
    assert!(world.rock(rock).unwrap().position(world.time).distance(leg.to) < 1000);
}

#[test]
fn fuel_from_a_far_rock_never_pays_back() {
    // Поэтому старатель и живёт у воды, см. решение 21 в плане.
    for cargo in [1, 20, 1000].map(Mass::tons) {
        let back = burn_to_arrive_with(HARVESTER_DRY + cargo);
        let there = burn_to_arrive_with(HARVESTER_DRY + back);
        assert!(there + back > cargo.part(80, 84));
    }
}

#[test]
fn empty_rock_is_a_disappointment() {
    let mut world = world();
    fill_store(&mut world);
    let rock = metal_rock(&world);
    let job = Order::Mine { rock, good: Good::Water, amount: Mass::tons(5), deliver: Depot::Home };
    order(&mut world, YOLO, job, true);
    run_until(&mut world, 20, |news| matches!(news, News::Failed { why: Failure::NothingToMine, .. }));
}

#[test]
fn last_crumbs_are_brought_home_but_the_task_stops_repeating() {
    let mut world = world();
    let rock = home_rock(&world);
    world.rocks[0].deposit[Good::Water] = Mass::tons(1);
    let job = Order::Mine { rock, good: Good::Water, amount: Mass::tons(5), deliver: Depot::Home };
    order(&mut world, YOLO, job, true);
    let events = run_until(&mut world, 3, |news| matches!(news, News::Done { .. }));
    assert!(events.iter().any(|event| matches!(event.news, News::RepeatStopped { .. })));
    assert_eq!(world.ships[MODULE].hold[Good::Water], Mass::tons(1));
}

#[test]
fn dead_battery_means_silence_and_no_work() {
    let mut world = world();
    let rock = home_rock(&world);
    let job = Order::Mine { rock, good: Good::Water, amount: Mass::tons(5), deliver: Depot::Home };
    order(&mut world, YOLO, job, false);
    run_until(&mut world, 1, |_| true);
    world.ships[YOLO].battery = 0;
    assert!(!world.is_digging(YOLO));
}

#[test]
fn foreign_ships_do_not_listen() {
    let mut world = world();
    let ship = world.ships[YOLO].id;
    world.settle();
    let stranger = ProspectorId(1);
    assert_eq!(world.execute(stranger, Command::Cancel { ship }), Err(Refusal::UnknownShip));
}
