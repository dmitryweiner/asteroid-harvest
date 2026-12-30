use super::*;
use crate::balance::*;

fn set(world: &mut World, mode: Processor) {
    world.execute(ME, Command::SetProcessor(mode)).unwrap();
}

/// Убирает горючее, оставляет только воздух для дыхания.
fn only_breath(world: &mut World) {
    let store = &mut world.ships[MODULE].hold;
    store[Good::Methane] = Mass::ZERO;
    store[Good::Oxygen] = BREATH_PER_DAY.part(FIRST_BREATH_DAYS, 1);
}

#[test]
fn without_care_oxygen_lasts_sixty_days() {
    let mut world = world();
    only_breath(&mut world);
    let events = run_until(&mut world, 61, |news| matches!(news, News::Suffocated));
    assert!(world.time > 59 * DAY);
    assert!(!world.prospectors[0].alive);
    let alarms = events.iter().filter(|event| matches!(event.news, News::OxygenLow { .. })).count();
    assert_eq!(alarms, OXYGEN_ALARMS.len());
    assert_eq!(world.execute(ME, Command::SetProcessor(Processor::Off)), Err(Refusal::Dead));
}

#[test]
fn prospector_lives_on_his_own_water() {
    let mut world = world();
    only_breath(&mut world);
    set(&mut world, Processor::Oxygen);
    let job = Order::Mine {
        rock: home_rock(&world),
        good: Good::Water,
        amount: Mass::tons(1),
        deliver: Depot::Home,
    };
    order(&mut world, YOLO, job, false);
    run_days(&mut world, 200);
    assert!(world.prospectors[0].alive);
    assert!(breath_days(world.ships[MODULE].hold[Good::Oxygen]) > 500);
}

#[test]
fn prospector_who_fills_the_harvester_to_the_brim_suffocates() {
    let mut world = world();
    // Метана с запасом, поэтому кислород уйдёт до последнего грамма.
    world.ships[MODULE].hold[Good::Methane] = Mass::tons(20);
    let ship = world.ships[YOLO].id;
    let rock = metal_rock(&world);
    let job = Order::Mine { rock, good: Good::Iron, amount: Mass::tons(20), deliver: Depot::Home };
    assert!(world.estimate(ME, ship, &job).unwrap().breath_days <= 60);
    world.execute(ME, Command::Refuel { ship, mass: Mass::tons(100) }).unwrap();
    run_until(&mut world, 1, |news| matches!(news, News::Suffocated));
}

#[test]
fn big_refuelling_takes_the_processor_about_eighteen_days() {
    let mut world = world();
    let store = &mut world.ships[MODULE].hold;
    *store = Stock::default();
    store[Good::Oxygen] = Mass::kg(100);
    store[Good::Water] = Mass::tons(18);
    store[Good::Hydrocarbons] = Mass::tons(3);
    set(&mut world, Processor::Fuel);
    run_until(&mut world, 25, |news| matches!(news, News::ProcessorStarved));
    let days = world.time / DAY;
    assert!((16..=19).contains(&days), "{days}");
    // Последние граммы теряются на округлении.
    assert!((3999..=4000).contains(&world.ships[MODULE].hold[Good::Methane].whole_kg()));
}

#[test]
fn module_can_move_with_everything_it_has() {
    let mut world = world();
    let module = world.ships[MODULE].id;
    let to = Destination::Rock(metal_rock(&world));
    let promised = world.estimate(ME, module, &Order::Fly { to }).unwrap();
    order(&mut world, MODULE, Order::Fly { to }, false);
    run_until(&mut world, 10, |news| matches!(news, News::Done { .. }));
    assert!((world.time - promised.duration).abs() < MINUTE);
    assert_eq!(world.ships[MODULE].place(), Some(Place::Rock(metal_rock(&world))));
    assert!(world.prospectors[0].alive);
    // Комбайн остался на старом месте и найдёт дом на новом.
    order(&mut world, YOLO, Order::Fly { to: Destination::Home }, false);
    let events = run_until(&mut world, 1, |news| matches!(news, News::Failed { .. }));
    assert!(events.iter().any(|event| matches!(event.news, News::Failed { why: Failure::NoFuel, .. })));
}

#[test]
fn module_on_ceres_trades_by_itself() {
    let mut world = world();
    assert_eq!(world.execute(ME, Command::PickUp), Err(Refusal::NotOnCeres));
    world.ships[MODULE].location = Location::At(Place::Ceres);
    world.execute(ME, Command::Buy(Purchase::Part(Node::Panels))).unwrap();
    world.execute(ME, Command::PickUp).unwrap();
    assert_eq!(world.ships[MODULE].parts.count(Node::Panels), 1);
    let before = world.prospectors[0].money;
    world.execute(ME, Command::Sell { good: Good::Methane, mass: Mass::tons(1) }).unwrap();
    assert_eq!(world.prospectors[0].money - before, 5_000);
}

#[test]
fn printer_turns_materials_into_parts() {
    let mut world = world();
    for node in [Node::Engine, Node::Drill] {
        world.execute(ME, Command::Print(node)).unwrap();
        assert_eq!(world.execute(ME, Command::Print(node)), Err(Refusal::Busy));
        run_until(&mut world, 5, |news| matches!(news, News::Printed { .. }));
        assert_eq!(world.ships[MODULE].parts.count(node), 1);
    }
    assert_eq!(world.time, 2 * PRINT_TIME);
    assert_eq!(world.execute(ME, Command::Print(Node::Drill)), Err(Refusal::NoMaterials));
}
