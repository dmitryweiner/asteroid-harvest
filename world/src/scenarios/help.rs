use super::*;
use crate::balance::*;

/// Модуль без горючего, а YOLO812 вдали с пустыми баками. Денег `money`, дышать `days` суток.
fn dead_end(money: i64, days: i64) -> World {
    let mut world = world();
    world.prospectors[0].money = money;
    let store = &mut world.ships[MODULE].hold;
    store[Good::Methane] = Mass::ZERO;
    store[Good::Oxygen] = BREATH_PER_DAY.part(days, 1);
    world.ships[YOLO].location = Location::At(Place::Rock(metal_rock(&world)));
    world.ships[YOLO].hold[Good::Iron] = Mass::tons(3);
    world
}

fn call(world: &mut World) -> Result<(), Refusal> {
    world.execute(ME, Command::CallForHelp)
}

#[test]
fn neighbour_comes_in_a_week_and_the_harvester_gets_home() {
    let mut world = dead_end(50_000, 20);
    assert!(world.view(ME).ships[YOLO].stranded);
    call(&mut world).unwrap();
    assert_eq!((world.prospectors[0].money, world.prospectors[0].debt), (30_000, 0));
    assert_eq!(call(&mut world), Err(Refusal::AlreadyCalled));

    run_until(&mut world, 8, |news| *news == News::HelpCame);
    assert_eq!(world.time, SOS_WAIT);
    let days = world.view(ME).breath_days;
    assert!((SOS_BREATH_DAYS + 12..=SOS_BREATH_DAYS + 13).contains(&days), "{days}");

    // Горючего ровно на пустой перелёт, поэтому железо придётся выбросить.
    let view = world.view(ME);
    assert!(!view.ships[YOLO].stranded && view.ships[YOLO].excess.is_some());
    let ship = world.ships[YOLO].id;
    world.execute(ME, Command::Lighten { ship }).unwrap();
    order(&mut world, YOLO, Order::Fly { to: Destination::Home }, false);
    run_until(&mut world, 10, |news| matches!(news, News::Done { .. }));
    assert!(world.is_home(YOLO));
}

#[test]
fn help_on_credit_is_paid_back_from_half_of_the_sales() {
    let mut world = dead_end(500, 20);
    call(&mut world).unwrap();
    assert_eq!((world.prospectors[0].money, world.prospectors[0].debt), (500, SOS_COST));

    world.ships[YOLO].location = Location::At(Place::Ceres);
    world.ships[YOLO].hold[Good::Nickel] = Mass::tons(100);
    world.sell(YOLO, Good::Nickel, Mass::tons(1));
    assert_eq!((world.prospectors[0].money, world.prospectors[0].debt), (5_500, 15_000));
    // Больше долга не удержат.
    world.sell(YOLO, Good::Nickel, Mass::tons(10));
    assert_eq!((world.prospectors[0].money, world.prospectors[0].debt), (5_500 + 85_000, 0));
}

#[test]
fn help_is_only_for_those_in_trouble_and_with_a_radio() {
    let mut fine = world();
    assert_eq!(call(&mut fine), Err(Refusal::NotInTrouble));
    let mut mute = dead_end(50_000, 20);
    mute.break_node(MODULE, Node::Transmitter);
    assert_eq!(call(&mut mute), Err(Refusal::NoRadio));
}

#[test]
fn neighbour_does_not_hurry() {
    let mut world = dead_end(50_000, 5);
    call(&mut world).unwrap();
    run_until(&mut world, 8, |news| *news == News::Suffocated);
    assert!(run_days(&mut world, 5).is_empty(), "погибшему помощь не засчитывают");
}

#[test]
fn camp_without_water_gets_fuel_for_a_trip_to_ceres() {
    let mut world = dead_end(0, 20);
    let metal = Location::At(Place::Rock(metal_rock(&world)));
    world.ships[MODULE].location = metal.clone();
    world.ships[YOLO].location = metal;
    call(&mut world).unwrap();
    run_until(&mut world, 8, |news| matches!(news, News::HelpRefueled { .. }));
    order(&mut world, YOLO, Order::Haul { good: Good::Iron, amount: Mass::tons(1) }, false);
    assert!(world.ships[YOLO].propellant >= Mass::tons(9));
    world.ships[MODULE].hold[Good::Iron] = Mass::tons(2);
    run_until(&mut world, 30, |news| matches!(news, News::Sold { .. }));
}

#[test]
fn old_saves_without_debt_still_open() {
    let world = world();
    let mut json = serde_json::to_value(&world).unwrap();
    let who = json["prospectors"][0].as_object_mut().unwrap();
    who.remove("debt").unwrap();
    who.remove("help_at").unwrap();
    assert_eq!(serde_json::from_value::<World>(json).unwrap(), world);
}
