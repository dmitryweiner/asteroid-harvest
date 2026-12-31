//! Ионный и термоядерный двигатели.

use super::*;
use crate::balance::*;

/// Мир, где у корабля уже стоит такой двигатель, а на складе есть вода.
fn fitted(ship: usize, drive: Drive) -> World {
    let mut world = world();
    world.ships[ship].drive = drive;
    world.ships[MODULE].hold[Good::Water] = Mass::tons(30);
    world
}

fn refit(world: &mut World, ship: usize, drive: Drive) -> Result<(), Refusal> {
    let ship = world.ships[ship].id;
    world.execute(ME, Command::Refit { ship, drive })
}

fn fly(to: Destination) -> Order {
    Order::Fly { to }
}

fn failed(world: &mut World) -> Failure {
    let events = run_until(world, 1, |news| matches!(news, News::Failed { .. }));
    let Some(News::Failed { why, .. }) = events.last().map(|event| event.news.clone()) else { panic!() };
    why
}

#[test]
fn ceres_swaps_the_engine_and_buys_the_old_fuel() {
    let mut world = world();
    world.prospectors[0].money = 60_000;
    assert_eq!(refit(&mut world, YOLO, Drive::Ion), Err(Refusal::NotOnCeres));
    world.ships[YOLO].location = Location::At(Place::Ceres);
    world.ships[YOLO].propellant = Mass::tons(10);
    world.ships[YOLO].nodes[Node::Engine as usize].broken = true;
    assert_eq!(refit(&mut world, YOLO, Drive::Fusion), Err(Refusal::NoMoney));
    refit(&mut world, YOLO, Drive::Ion).unwrap();
    // 2 т метана и 8 т кислорода по цене продажи.
    assert_eq!(world.prospectors[0].money, 10_000 + 800);
    let ship = &world.ships[YOLO];
    assert!(ship.propellant.is_zero() && ship.works(Node::Engine));
    assert_eq!(ship.dry_mass(), HARVESTER_DRY + Mass::tons(2));
    assert_eq!(refit(&mut world, YOLO, Drive::Ion), Err(Refusal::Nothing));
    assert_eq!(world.view(ME).ships[YOLO].drive, Drive::Ion);
}

#[test]
fn everybody_hears_about_a_fusion_engine() {
    let mut world = world();
    world.prospectors[0].money = PENSION;
    world.ships[MODULE].location = Location::At(Place::Ceres);
    let before = format!("{:?}", world.prospectors[0].danger);
    refit(&mut world, MODULE, Drive::Fusion).unwrap();
    assert_eq!(world.prospectors[0].money, 0);
    let after = format!("{:?}", world.prospectors[0].danger);
    assert!(before.contains("fame: 0") && after.contains(&format!("fame: {FUSION_FAME}")), "{after}");
}

#[test]
fn water_engines_go_around_the_belt_for_months_without_getting_stuck() {
    for (drive, days, water) in [(Drive::Ion, 60..140, 300..3_000), (Drive::Fusion, 8..25, 5_000..20_000)] {
        let mut world = fitted(YOLO, drive);
        let methane = world.ships[MODULE].hold[Good::Methane];
        let rock = metal_rock(&world);
        let job = Order::Mine { rock, good: Good::Iron, amount: Mass::tons(20), deliver: Depot::Home };
        let ship = world.ships[YOLO].id;
        let estimate = world.estimate(ME, ship, &job).unwrap();
        assert!(water.contains(&estimate.fuel.whole_kg()), "{drive:?}: {estimate:?}");
        assert!(days.contains(&(estimate.duration / DAY)), "{drive:?}: {} сут", estimate.duration / DAY);

        order(&mut world, YOLO, job, true);
        run_until(&mut world, 200, |news| matches!(news, News::CycleDone { .. }));
        assert!((world.time - estimate.duration).abs() < DAY, "{} {}", world.time, estimate.duration);
        for _ in 0..2 {
            let events = run_until(&mut world, 200, |news| matches!(news, News::CycleDone { .. }));
            let bad = |news: &News| matches!(news, News::LowReturnFuel { .. } | News::RepeatStopped { .. });
            assert!(!events.iter().any(|event| bad(&event.news)), "{events:?}");
        }
        assert_eq!(world.ships[MODULE].hold[Good::Methane], methane);
        assert_eq!(world.ships[MODULE].hold[Good::Iron].whole_kg() / 1000, 60);
    }
}

#[test]
fn ion_harvester_sells_on_ceres_and_buys_water_there() {
    let mut world = fitted(YOLO, Drive::Ion);
    let rock = metal_rock(&world);
    let job = Order::Mine { rock, good: Good::Iron, amount: Mass::tons(20), deliver: Depot::Ceres };
    order(&mut world, YOLO, job, true);
    run_until(&mut world, 200, |news| matches!(news, News::CycleDone { .. }));
    let events = run_until(&mut world, 2, |news| matches!(news, News::Departed { .. }));
    let paid = events.iter().find_map(|event| match event.news {
        News::Refueled { paid, .. } => Some(paid),
        _ => None,
    });
    assert!((1..1_000).contains(&paid.unwrap()), "{paid:?}");
}

#[test]
fn ion_engine_needs_panels_and_fusion_does_not() {
    for (drive, flies) in [(Drive::Ion, false), (Drive::Fusion, true)] {
        let mut world = fitted(YOLO, drive);
        world.ships[YOLO].nodes[Node::Panels as usize].broken = true;
        order(&mut world, YOLO, fly(Destination::Ceres), false);
        if flies {
            run_until(&mut world, 1, |news| matches!(news, News::Departed { .. }));
        } else {
            assert_eq!(failed(&mut world), Failure::BrokenPanels);
        }
    }
}

#[test]
fn harvester_fills_its_tanks_from_the_hold() {
    let mut world = fitted(YOLO, Drive::Ion);
    world.ships[YOLO].location = Location::At(Place::Rock(metal_rock(&world)));
    let nickel = Mass::tons(10);
    world.ships[YOLO].hold[Good::Nickel] = nickel;
    assert!(world.view(ME).ships[YOLO].stranded);
    world.ships[YOLO].hold[Good::Water] = Mass::tons(3);
    let view = world.view(ME);
    assert!(!view.ships[YOLO].stranded && view.ships[YOLO].excess.is_none());
    order(&mut world, YOLO, fly(Destination::Home), false);
    run_until(&mut world, 60, |news| matches!(news, News::Done { .. }));
    assert!(world.is_home(YOLO));
    assert_eq!(world.ships[YOLO].hold[Good::Nickel], nickel);
    assert!(world.ships[YOLO].hold[Good::Water] > Mass::tons(1));
}

#[test]
fn overloaded_ion_harvester_throws_just_enough() {
    let mut world = fitted(YOLO, Drive::Ion);
    world.ships[YOLO].location = Location::At(Place::Rock(metal_rock(&world)));
    world.ships[YOLO].hold[Good::Iron] = Mass::tons(20);
    let ship = world.ships[YOLO].id;
    let full = world.estimate(ME, ship, &fly(Destination::Home)).unwrap().fuel;
    world.ships[YOLO].propellant = full.part(75, 100);
    order(&mut world, YOLO, fly(Destination::Home), false);
    let Failure::Overloaded { excess } = failed(&mut world) else {
        panic!("должен просить облегчить")
    };
    assert!((Mass::tons(1)..Mass::tons(20)).contains(&excess), "{excess:?}");
    world.execute(ME, Command::Lighten { ship }).unwrap();
    order(&mut world, YOLO, fly(Destination::Home), false);
    run_until(&mut world, 60, |news| matches!(news, News::Done { .. }));
    assert!(world.is_home(YOLO));
}

#[test]
fn neighbour_brings_water_to_a_dry_ion_harvester() {
    let mut world = fitted(YOLO, Drive::Ion);
    world.ships[YOLO].location = Location::At(Place::Rock(metal_rock(&world)));
    world.execute(ME, Command::CallForHelp).unwrap();
    run_until(&mut world, 8, |news| matches!(news, News::HelpRefueled { .. }));
    order(&mut world, YOLO, fly(Destination::Home), false);
    run_until(&mut world, 60, |news| matches!(news, News::Done { .. }));
    assert!(world.is_home(YOLO));
}

#[test]
fn methane_does_not_go_into_a_water_tank() {
    let mut world = fitted(YOLO, Drive::Ion);
    let place = world.ships[YOLO].place().unwrap();
    let other = world.add_ship(ME, ShipKind::Harvester, "ABC123".into(), place);
    world.ships[other].propellant = Mass::tons(10);
    let target = world.ships[YOLO].id;
    assert!(world.help(other, target, None, Mass::tons(5)));
    assert!(world.ships[YOLO].propellant.is_zero());
    world.ships[other].drive = Drive::Fusion;
    assert!(world.help(other, target, None, Mass::tons(5)));
    assert_eq!(world.ships[YOLO].propellant, Mass::tons(5));
}

#[test]
fn module_flies_on_water_from_the_store() {
    // Склад – 40 т горючего и 30 т воды, поэтому на ионном это очень долго.
    for (drive, days) in [(Drive::Ion, 65..85), (Drive::Fusion, 5..8)] {
        let mut world = fitted(MODULE, drive);
        world.execute(ME, Command::SetProcessor(Processor::Oxygen)).unwrap();
        let ship = world.ships[MODULE].id;
        let estimate = world.estimate(ME, ship, &fly(Destination::Ceres)).unwrap();
        assert!(days.contains(&(estimate.duration / DAY)), "{drive:?}: {} сут", estimate.duration / DAY);
        order(&mut world, MODULE, fly(Destination::Ceres), false);
        run_until(&mut world, 1, |news| matches!(news, News::Departed { .. }));
        let water = world.ships[MODULE].hold[Good::Water];
        assert!(((Mass::tons(30) - water) - estimate.fuel).whole_kg().abs() < 20, "{estimate:?}");
        run_days(&mut world, 1);
        let idle = world.ships[MODULE].hold[Good::Water] == water;
        assert_eq!(idle, drive == Drive::Ion, "ионный забирает весь ток, {drive:?}");
        assert!(world.ships[MODULE].has_power());
        run_until(&mut world, 90, |news| matches!(news, News::Done { .. }));
        assert_eq!(world.ships[MODULE].place(), Some(Place::Ceres));
    }
}

#[test]
fn module_without_water_asks_for_it() {
    let mut world = fitted(MODULE, Drive::Fusion);
    world.ships[MODULE].hold[Good::Water] = Mass::tons(1);
    order(&mut world, MODULE, fly(Destination::Ceres), false);
    assert_eq!(failed(&mut world), Failure::NoFuel);
    world.ships[MODULE].location = Location::At(Place::Ceres);
    let hold = world.ships[MODULE].hold.clone();
    let water = fuel_to_add(Drive::Fusion, &hold, Mass::ZERO, 1);
    world.execute(ME, Command::FuelUp { mass: water }).unwrap();
    assert_eq!(world.prospectors[0].money, FIRST_MONEY - water.whole_kg() / 5);
    let home = home_rock(&world);
    order(&mut world, MODULE, fly(Destination::Rock(home)), false);
    run_until(&mut world, 1, |news| matches!(news, News::Departed { .. }));
}

#[test]
fn reactor_almost_doubles_the_processor_and_works_without_panels() {
    let oxygen = |drive, broken| {
        let mut world = fitted(MODULE, drive);
        world.ships[MODULE].nodes[Node::Panels as usize].broken = broken;
        world.execute(ME, Command::SetProcessor(Processor::Oxygen)).unwrap();
        run_days(&mut world, 3);
        (Mass::tons(30) - world.ships[MODULE].hold[Good::Water]).whole_kg()
    };
    let (plain, fusion) = (oxygen(Drive::Methane, false), oxygen(Drive::Fusion, false));
    assert!((180..200).contains(&(fusion * 100 / plain)), "{fusion} {plain}");
    assert!(oxygen(Drive::Fusion, true) > plain * 8 / 10);
    assert_eq!(oxygen(Drive::Methane, true), 0);
}

#[test]
fn ion_thrust_does_not_outrun_pirates() {
    for (drive, escapes) in [(Drive::Ion, false), (Drive::Fusion, true)] {
        let mut world = fitted(MODULE, drive);
        world.execute(ME, Command::Guard(Guard::Watch)).unwrap();
        world.start_raid(ME, 2 * HOUR);
        run_until(&mut world, 1, |news| matches!(news, News::StrangerBrakes { .. }));
        order(&mut world, MODULE, fly(Destination::Ceres), false);
        if escapes {
            run_until(&mut world, 1, |news| matches!(news, News::RaidOutrun));
        } else {
            assert_eq!(failed(&mut world), Failure::TooSlowToFlee);
        }
    }
    let mut world = fitted(YOLO, Drive::Ion);
    world.ships[YOLO].location = Location::At(Place::Rock(metal_rock(&world)));
    world.ships[YOLO].propellant = Mass::tons(5);
    world.start_ambush(ME, YOLO);
    order(&mut world, YOLO, fly(Destination::Home), false);
    assert_eq!(failed(&mut world), Failure::TooSlowToFlee);
}

#[test]
fn new_harvester_can_come_with_an_ion_engine() {
    let mut world = world();
    let price = HARVESTER_PRICE + engine_price(Drive::Ion);
    world.prospectors[0].money = price;
    world.execute(ME, Command::Buy(Purchase::IonHarvester)).unwrap();
    assert_eq!(world.prospectors[0].money, 0);
    run_until(&mut world, 60, |news| matches!(news, News::Introduced { .. }));
    let newcomer = world.ships.last().unwrap();
    assert_eq!((newcomer.drive, newcomer.place()), (Drive::Ion, world.ships[MODULE].place()));
    assert!(newcomer.propellant >= NEW_HARVESTER_WATER);
}

#[test]
fn games_saved_before_the_engines_still_open() {
    let mut world = world();
    fill_store(&mut world);
    order(&mut world, YOLO, fly(Destination::Ceres), false);
    run_until(&mut world, 1, |news| matches!(news, News::Departed { .. }));
    let mut save = serde_json::to_value(&world).unwrap();
    for ship in save["ships"].as_array_mut().unwrap() {
        ship.as_object_mut().unwrap().remove("drive");
    }
    let leg = save["ships"][YOLO]["location"]["Flying"].as_object_mut().unwrap();
    assert!(leg.remove("thrust").is_some());
    let loaded: World = serde_json::from_value(save).unwrap();
    assert_eq!(loaded, world);
}

/// Сколько кредитов в сутки приносят `fleet` комбайнов, которые возят углеводороды из дома на Цереру.
fn income_per_day(drive: Drive, fleet: i64) -> i64 {
    let mut world = fitted(YOLO, drive);
    fill_store(&mut world);
    let ship = world.ships[YOLO].id;
    let good = Good::Hydrocarbons;
    let job = Order::Mine { rock: home_rock(&world), good, amount: Mass::tons(20), deliver: Depot::Ceres };
    let there = world.estimate(ME, ship, &job).unwrap();
    world.ships[YOLO].location = Location::At(Place::Ceres);
    let back = world.estimate(ME, ship, &fly(Destination::Home)).unwrap();
    let fuel = there.fuel + back.fuel;
    // Топливо комбайн копает сам, а горючее ещё и делает переработчик, один на всех.
    let (water, carbon) = if drive.burns_water() { (fuel, Mass::ZERO) } else { raw_for_fuel(fuel) };
    let dig = |good, mass: Mass| mass.times(drill_per_day(good).per_second_of_day());
    let trip = there.duration + back.duration + dig(Good::Water, water) + dig(good, carbon);
    let brewing = if drive.burns_water() { 0 } else { fuel.times(fuel_per_day(drive).per_second_of_day()) };
    let trip = (trip / fleet).max(brewing);
    20_000 * price(good).sell / 100 * DAY / trip
}

#[test]
fn ion_engine_is_for_a_fleet_and_methane_for_a_single_harvester() {
    let table = [1, 2, 4, 6].map(|fleet| Drive::ALL.map(|drive| income_per_day(drive, fleet)));
    println!("кр в сутки у 1, 2, 4 и 6 комбайнов (метан, ионный, термоядерный): {table:?}");
    let [one, _, _, six] = table;
    assert!(one[1] < one[0], "{table:?}");
    assert!(six[1] > six[0], "{table:?}");
    assert!(one[2] > one[0], "{table:?}");
}
