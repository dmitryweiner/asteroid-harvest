//! Возврат с полпути.

use super::*;

fn depart(world: &mut World, ship: usize, order_: Order) {
    order(world, ship, order_, false);
    run_until(world, 1, |news| matches!(news, News::Departed { .. }));
}

fn run(world: &mut World, seconds: Time) {
    (0..seconds).for_each(|_| world.tick());
}

fn turn(world: &mut World, ship: usize) -> Result<(), Refusal> {
    let ship = world.ships[ship].id;
    world.execute(ME, Command::TurnBack { ship })
}

fn chance(world: &World, ship: usize) -> Option<TurnBack> {
    world.turn_back(ME, world.ships[ship].id)
}

/// На Цереру с грузом: топлива только в один конец.
fn one_way() -> World {
    let mut world = world();
    world.ships[MODULE].hold[Good::Hydrocarbons] = Mass::tons(20);
    let haul = Order::Haul { good: Good::Hydrocarbons, amount: Mass::tons(20) };
    depart(&mut world, YOLO, haul);
    world
}

#[test]
fn one_way_flight_can_be_cancelled_only_while_speeding_up() {
    let mut world = one_way();
    let start = world.time;
    let until = chance(&world, YOLO).unwrap().until - start;
    assert!((40 * MINUTE..50 * MINUTE).contains(&until), "{until}");
    run(&mut world, until - 1);
    assert_eq!(chance(&world, YOLO).unwrap().until, start + until, "срок не сдвигается");
    run(&mut world, 2);
    assert_eq!(chance(&world, YOLO), None);
    assert_eq!(turn(&mut world, YOLO), Err(Refusal::NoWayBack));
}

#[test]
fn harvester_comes_back_with_its_cargo_and_forgets_the_order() {
    let mut world = one_way();
    let home = world.ships[MODULE].place();
    run(&mut world, 20 * MINUTE);
    let (before, plan) = (world.ship_position(YOLO), chance(&world, YOLO).unwrap());
    turn(&mut world, YOLO).unwrap();
    assert_eq!(world.ship_position(YOLO), before, "корабль не прыгает");
    // Сначала ещё улетает: тормозит столько же, сколько разгонялся.
    let centre = world.ships[MODULE].id;
    let away = |world: &World| {
        world.ship_position(YOLO).distance(world.ship_position(world.ship_index(centre).unwrap()))
    };
    let first = away(&world);
    run(&mut world, 20 * MINUTE);
    assert!((away(&world) - 2 * first).abs() < first / 50, "{} {first}", away(&world));
    assert_eq!(chance(&world, YOLO), None, "второй раз не повернуть");
    run_until(&mut world, 1, |news| matches!(news, News::Arrived { .. }));
    assert_eq!(world.time, plan.arrive);
    // 20 минут торможения и 40 обратно. Ещё пара минут – потому что дом за это время сдвинулся.
    assert!((80 * MINUTE..85 * MINUTE).contains(&world.time), "{}", world.time);
    let ship = &world.ships[YOLO];
    assert_eq!((ship.place(), &ship.task), (home, &None));
    assert_eq!(ship.hold[Good::Hydrocarbons], Mass::tons(20));
    assert!(ship.propellant >= Mass::ZERO && ship.propellant < Mass::tons(8), "{:?}", ship.propellant);
}

#[test]
fn fuel_for_the_way_back_lets_it_turn_until_the_middle() {
    let mut world = world();
    let rock = metal_rock(&world);
    depart(&mut world, YOLO, Order::Fly { to: Destination::Rock(rock) });
    let Location::Flying(leg) = world.ships[YOLO].location.clone() else { panic!() };
    let middle = leg.depart + (leg.arrive - leg.depart) / 2;
    assert!((chance(&world, YOLO).unwrap().until - middle).abs() <= 1);
    run(&mut world, 2 * DAY);
    let plan = chance(&world, YOLO).unwrap();
    // Обратно почти столько же, сколько уже летел.
    assert!((plan.arrive - world.time - 2 * DAY).abs() < 4 * HOUR, "{}", plan.arrive - world.time);
    let fuel = world.ships[YOLO].mass();
    turn(&mut world, YOLO).unwrap();
    assert!(world.ships[YOLO].mass() < fuel + leg.burn);
    run_until(&mut world, 4, |news| matches!(news, News::Arrived { .. }));
    assert!(world.is_home(YOLO));
}

#[test]
fn dumping_the_cargo_makes_the_return_possible() {
    let mut world = one_way();
    run(&mut world, 2 * HOUR);
    assert_eq!(chance(&world, YOLO), None);
    let ship = world.ships[YOLO].id;
    world.execute(ME, Command::Dump { ship }).unwrap();
    let slow = chance(&world, YOLO).unwrap();
    assert!(slow.arrive - world.time > 2 * HOUR);
    turn(&mut world, YOLO).unwrap();
    run_until(&mut world, 2, |news| matches!(news, News::Arrived { .. }));
}

#[test]
fn water_engines_turn_back_too() {
    for (drive, hours) in [(Drive::Ion, 48), (Drive::Fusion, 5)] {
        let mut world = world();
        world.ships[YOLO].drive = drive;
        world.ships[MODULE].hold[Good::Water] = Mass::tons(30);
        depart(&mut world, YOLO, Order::Fly { to: Destination::Ceres });
        run(&mut world, hours * HOUR);
        let passed = world.time;
        let plan = chance(&world, YOLO).unwrap();
        turn(&mut world, YOLO).unwrap();
        run_until(&mut world, 30, |news| matches!(news, News::Arrived { .. }));
        assert_eq!(world.time, plan.arrive);
        // Тормозит t и возвращается ещё 2t, но дом дрейфует, и его приходится догонять.
        let back = world.time - passed;
        assert!((2 * passed..4 * passed).contains(&back), "{drive:?}: {back} {passed}");
        assert!(world.ships[YOLO].propellant >= Mass::ZERO);
    }
}

#[test]
fn module_turns_back_and_keeps_its_stock() {
    let mut world = world();
    let before = world.ships[MODULE].hold.total();
    depart(&mut world, MODULE, Order::Fly { to: Destination::Ceres });
    run(&mut world, 5 * MINUTE);
    turn(&mut world, MODULE).unwrap();
    run_until(&mut world, 1, |news| matches!(news, News::Arrived { .. }));
    let after = world.ships[MODULE].hold.total();
    assert!(before - after < Mass::tons(8), "{before:?} {after:?}");
    assert!(world.is_home(YOLO));
}

#[test]
fn silent_ship_does_not_hear_the_order() {
    let mut world = one_way();
    world.break_node(YOLO, Node::Transmitter);
    assert_eq!(chance(&world, YOLO), None);
    assert_eq!(turn(&mut world, YOLO), Err(Refusal::NoRadio));
}
