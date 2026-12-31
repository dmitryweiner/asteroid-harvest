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

/// YOLO812 у чужого астероида с полным трюмом воды, как в первой партии автора.
fn overloaded(propellant: Mass) -> World {
    let mut world = world();
    world.ships[YOLO].location = Location::At(Place::Rock(metal_rock(&world)));
    world.ships[YOLO].hold[Good::Water] = Mass::tons(19);
    world.ships[YOLO].hold[Good::Nickel] = Mass::tons(1);
    world.ships[YOLO].propellant = propellant;
    world
}

#[test]
fn overloaded_harvester_tells_how_much_to_throw_out() {
    let mut world = overloaded(Mass::kg(10_879));
    let home = Order::Fly { to: Destination::Home };
    order(&mut world, YOLO, home.clone(), false);
    let events = run_until(&mut world, 1, |news| matches!(news, News::Failed { .. }));
    let Some(News::Failed { why: Failure::Overloaded { excess }, .. }) =
        events.last().map(|event| event.news.clone())
    else {
        panic!("{events:?}")
    };
    assert!((12_800..12_900).contains(&excess.whole_kg()), "{excess:?}");
    assert_eq!(world.view(ME).ships[YOLO].excess, Some(excess));

    let ship = world.ships[YOLO].id;
    world.execute(ME, Command::Lighten { ship }).unwrap();
    // Выбросил воду, а никель дороже.
    assert_eq!(world.ships[YOLO].hold[Good::Water], Mass::tons(19) - excess);
    assert_eq!(world.ships[YOLO].hold[Good::Nickel], Mass::tons(1));
    assert_eq!(world.view(ME).ships[YOLO].excess, None);
    assert_eq!(world.execute(ME, Command::Lighten { ship }), Err(Refusal::Nothing));
    order(&mut world, YOLO, home, false);
    run_until(&mut world, 10, |news| matches!(news, News::Done { .. }));
    assert!(world.is_home(YOLO));
}

#[test]
fn throwing_cargo_out_is_not_offered_when_it_does_not_help() {
    // Даже пустому комбайну нужно около 5,8 т.
    let mut world = overloaded(Mass::tons(5));
    assert_eq!(world.view(ME).ships[YOLO].excess, None);
    order(&mut world, YOLO, Order::Fly { to: Destination::Home }, false);
    run_until(&mut world, 1, |news| matches!(news, News::Failed { why: Failure::NoFuel, .. }));
    // А на Церере горючее проще купить.
    let mut world = overloaded(Mass::tons(10));
    world.ships[YOLO].location = Location::At(Place::Ceres);
    assert_eq!(world.view(ME).ships[YOLO].excess, None);
}

#[test]
fn foreign_ships_do_not_listen() {
    let mut world = world();
    let ship = world.ships[YOLO].id;
    world.settle();
    let stranger = ProspectorId(1);
    assert_eq!(world.execute(stranger, Command::Cancel { ship }), Err(Refusal::UnknownShip));
}

#[test]
fn cargo_in_the_hold_makes_the_trip_dearer_until_it_is_unloaded() {
    let mut world = world();
    let ship = world.ships[YOLO].id;
    let fly = Order::Fly { to: Destination::Rock(metal_rock(&world)) };
    let empty = world.estimate(ME, ship, &fly).unwrap();
    assert_eq!(empty.fuel, empty.fuel_if_unloaded);
    assert_eq!(world.execute(ME, Command::Unload { ship }), Err(Refusal::Nothing));

    world.ships[YOLO].hold[Good::Water] = Mass::tons(9);
    let loaded = world.estimate(ME, ship, &fly).unwrap();
    assert!(loaded.fuel > empty.fuel.part(2, 1), "{loaded:?}");
    assert_eq!(loaded.fuel_if_unloaded, empty.fuel);

    world.execute(ME, Command::Unload { ship }).unwrap();
    assert_eq!(world.ships[MODULE].hold[Good::Water], Mass::tons(9));
    assert_eq!(world.estimate(ME, ship, &fly).unwrap().fuel, empty.fuel);
}

#[test]
fn heavy_module_flies_after_throwing_the_ballast() {
    // Так застрял автор: углеводородов столько, что горючего не хватает, а комбайн далеко и сломан.
    let mut world = world();
    world.ships[MODULE].hold[Good::Hydrocarbons] = Mass::tons(110);
    world.ships[MODULE].hold[Good::Nickel] = Mass::tons(5);
    world.ships[MODULE].hold[Good::Water] = Mass::tons(20);
    let parts = world.ships[MODULE].parts.mass();
    let fly = |world: &mut World| {
        order(world, MODULE, Order::Fly { to: Destination::Ceres }, false);
        world.tick();
        !matches!(world.ships[MODULE].location, Location::At(_))
    };
    assert!(!fly(&mut world));

    let throw = |good, mass| Command::Throw { good, mass };
    let excess = ballast_to_throw(Drive::Methane, &world.ships[MODULE].hold, parts).unwrap();
    // После переработки выбрасывать меньше: сырьё станет горючим.
    let later =
        ballast_to_throw(Drive::Methane, &after_processing(&world.ships[MODULE].hold), parts).unwrap();
    assert!(later + Mass::tons(20) < excess, "{later:?} {excess:?}");
    assert_eq!(world.execute(ME, throw(Good::Oxygen, excess)), Err(Refusal::Vital));
    assert_eq!(world.execute(ME, throw(Good::Methane, excess)), Err(Refusal::Vital));

    world.execute(ME, throw(Good::Hydrocarbons, excess - Mass::tons(1))).unwrap();
    assert!(!fly(&mut world), "тонны ещё не хватает");
    world.execute(ME, throw(Good::Hydrocarbons, Mass::tons(1))).unwrap();
    assert_eq!(ballast_to_throw(Drive::Methane, &world.ships[MODULE].hold, parts), None);
    assert!(fly(&mut world));
    world.ships[MODULE].hold[Good::Iron] = Mass::ZERO;
    assert_eq!(world.execute(ME, throw(Good::Iron, Mass::tons(1))), Err(Refusal::Nothing));
}

#[test]
fn ballast_does_not_help_without_propellant() {
    let mut hold = Stock::default();
    hold[Good::Hydrocarbons] = Mass::tons(5);
    assert_eq!(ballast_to_throw(Drive::Methane, &hold, Mass::ZERO), None);
}

#[test]
fn module_fuels_up_on_ceres_for_exactly_two_flights() {
    let mut world = world();
    let fuel = Mass::tons(1);
    assert_eq!(world.execute(ME, Command::FuelUp { mass: fuel }), Err(Refusal::NotOnCeres));
    world.ships[MODULE].location = Location::At(Place::Ceres);
    world.ships[MODULE].hold = Stock::default();
    world.ships[MODULE].hold[Good::Nickel] = Mass::tons(5);
    // Воздух: в горючее он без метана не пойдёт.
    world.ships[MODULE].hold[Good::Oxygen] = Mass::tons(6);
    let parts = world.ships[MODULE].parts.mass();
    let mass = fuel_to_add(Drive::Methane, &world.ships[MODULE].hold, parts, 2);
    world.prospectors[0].money = 0;
    assert_eq!(world.execute(ME, Command::FuelUp { mass }), Err(Refusal::NoMoney));

    world.prospectors[0].money = 200_000;
    world.execute(ME, Command::FuelUp { mass }).unwrap();
    assert_eq!(world.prospectors[0].money, 200_000 - mass.whole_kg() * 164 / 100);
    assert_eq!(propellant_in(&world.ships[MODULE].hold), mass);
    assert_eq!(fuel_to_add(Drive::Methane, &world.ships[MODULE].hold, parts, 2), Mass::ZERO);
    assert!(!fuel_to_add(Drive::Methane, &world.ships[MODULE].hold, parts, 3).is_zero());

    let rock = metal_rock(&world);
    for to in [Destination::Rock(rock), Destination::Ceres] {
        order(&mut world, MODULE, Order::Fly { to }, false);
        world.tick();
        let Location::Flying(leg) = world.ships[MODULE].location.clone() else {
            panic!("не взлетел")
        };
        world.ships[MODULE].location = Location::At(leg.bound);
        world.ships[MODULE].task = None;
    }
    let left = propellant_in(&world.ships[MODULE].hold);
    assert!(left < Mass::tons(1), "куплено не больше, чем надо: {left:?}");
}
