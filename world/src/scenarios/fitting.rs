//! Перегрузка, два двигателя на одном корабле, дополнительный трюм и баки.

use super::*;
use crate::balance::*;

fn second_harvester(world: &mut World, place: Place) -> usize {
    world.add_ship(ME, ShipKind::Harvester, "BRR007".into(), place)
}

fn send(world: &mut World, command: Command) -> Result<(), Refusal> {
    world.execute(ME, command)
}

#[test]
fn cargo_moves_between_ships_that_stand_together() {
    let mut world = world();
    let place = world.ships[MODULE].place().unwrap();
    let other = second_harvester(&mut world, place);
    let (module, yolo, brr) = (world.ships[MODULE].id, world.ships[YOLO].id, world.ships[other].id);
    world.ships[MODULE].hold[Good::Nickel] = Mass::tons(30);
    let give = |from, to, tons| Command::Transfer { from, to, good: Good::Nickel, mass: Mass::tons(tons) };
    send(&mut world, give(module, yolo, 25)).unwrap();
    assert_eq!(world.ships[YOLO].hold[Good::Nickel], HARVESTER_HOLD, "сколько поместилось");
    assert_eq!(send(&mut world, give(module, yolo, 1)), Err(Refusal::NoRoom));
    send(&mut world, give(yolo, brr, 5)).unwrap();
    assert_eq!(world.ships[other].hold[Good::Nickel], Mass::tons(5));
    send(&mut world, give(brr, module, 5)).unwrap();
    assert_eq!(world.ships[MODULE].hold[Good::Nickel], Mass::tons(15));
    assert_eq!(send(&mut world, give(brr, module, 5)), Err(Refusal::Nothing));
    assert_eq!(send(&mut world, give(yolo, yolo, 5)), Err(Refusal::NotTogether));

    world.ships[other].location = Location::At(Place::Ceres);
    assert_eq!(send(&mut world, give(yolo, brr, 5)), Err(Refusal::NotTogether));
}

#[test]
fn harvester_brings_parts_and_repairs_another_one() {
    let mut world = world();
    fill_store(&mut world);
    let rock = Place::Rock(metal_rock(&world));
    let other = second_harvester(&mut world, rock);
    for node in [Node::Drill, Node::Panels] {
        world.break_node(other, node);
        world.ships[MODULE].parts.add(node);
    }
    let (module, yolo, brr) = (world.ships[MODULE].id, world.ships[YOLO].id, world.ships[other].id);
    for node in [Node::Drill, Node::Panels] {
        send(&mut world, Command::TransferPart { from: module, to: yolo, node }).unwrap();
        assert_eq!(
            send(&mut world, Command::TransferPart { from: module, to: yolo, node }),
            Err(Refusal::NoPart)
        );
    }
    order(&mut world, YOLO, Order::Fly { to: Destination::Ship(brr) }, false);
    run_until(&mut world, 10, |news| matches!(news, News::Done { .. }));
    for node in [Node::Drill, Node::Panels] {
        send(&mut world, Command::Repair { ship: brr, node }).unwrap();
        assert!(world.ships[other].works(node));
    }
    assert_eq!(world.ships[YOLO].parts.total(), 0);
}

/// Комбайн на Церере, денег сколько угодно.
fn at_the_dock(drive: Drive) -> World {
    let mut world = world();
    world.prospectors[0].money = 10 * PENSION;
    world.ships[YOLO].location = Location::At(Place::Ceres);
    world.ships[YOLO].drive = drive;
    world
}

#[test]
fn two_water_engines_fit_together() {
    let mut world = at_the_dock(Drive::Methane);
    let ship = world.ships[YOLO].id;
    let add = |drive| Command::AddEngine { ship, drive };
    assert_eq!(send(&mut world, add(Drive::Ion)), Err(Refusal::WrongFuel));
    send(&mut world, Command::Refit { ship, drive: Drive::Ion }).unwrap();
    assert_eq!(send(&mut world, add(Drive::Ion)), Err(Refusal::Nothing));
    let before = world.prospectors[0].money;
    send(&mut world, add(Drive::Fusion)).unwrap();
    assert_eq!(before - world.prospectors[0].money, engine_price(Drive::Fusion));
    let fitted = &world.ships[YOLO];
    assert!(fitted.has_drive(Drive::Ion) && fitted.has_drive(Drive::Fusion));
    assert_eq!(fitted.dry_mass(), HARVESTER_DRY + Mass::tons(5));
    assert_eq!(send(&mut world, Command::Refit { ship, drive: Drive::Ion }), Err(Refusal::Nothing));
    // Метановый двигатель – это снова один двигатель.
    send(&mut world, Command::Refit { ship, drive: Drive::Methane }).unwrap();
    assert_eq!(world.ships[YOLO].dry_mass(), HARVESTER_DRY);
}

/// Дома комбайн с двумя двигателями, на складе вода.
fn twin() -> World {
    let mut world = world();
    world.ships[YOLO].drive = Drive::Ion;
    world.ships[YOLO].spare = Some(Spare { drive: Drive::Fusion, wear: Wear::default() });
    world.ships[MODULE].hold[Good::Water] = Mass::tons(40);
    world
}

#[test]
fn every_order_chooses_its_engine() {
    let mut world = twin();
    let ship = world.ships[YOLO].id;
    let fly = |to| Order::Fly { to };
    let plan = |world: &World, drive| world.estimate_on(ME, ship, &fly(Destination::Ceres), drive).unwrap();
    let (slow, fast) = (plan(&world, Drive::Ion), plan(&world, Drive::Fusion));
    assert!(slow.duration > 8 * fast.duration && slow.fuel.part(4, 1) < fast.fuel, "{slow:?} {fast:?}");

    let go = |to, drive| Command::Order { ship, order: fly(to), repeat: false, drive: Some(drive) };
    send(&mut world, go(Destination::Ceres, Drive::Fusion)).unwrap();
    run_until(&mut world, 10, |news| matches!(news, News::Done { .. }));
    assert!((world.time - fast.duration).abs() < HOUR);
    assert_eq!(world.ships[YOLO].drive, Drive::Fusion, "помнит последний выбор");
    // Износ у каждого свой.
    assert_eq!(world.ships[YOLO].spare.as_ref().unwrap().wear, Wear::default());
    send(&mut world, go(Destination::Home, Drive::Ion)).unwrap();
    run_until(&mut world, 80, |news| matches!(news, News::Done { .. }));
    assert!(world.time > 30 * DAY);
}

#[test]
fn broken_engine_is_backed_up_by_the_other() {
    let mut world = twin();
    world.break_node(YOLO, Node::Engine);
    let ship = world.ships[YOLO].id;
    let go = |drive| Command::Order {
        ship,
        order: Order::Fly { to: Destination::Ceres },
        repeat: false,
        drive: Some(drive),
    };
    send(&mut world, go(Drive::Ion)).unwrap();
    run_until(&mut world, 1, |news| matches!(news, News::Failed { why: Failure::BrokenEngine, .. }));
    send(&mut world, go(Drive::Fusion)).unwrap();
    run_until(&mut world, 1, |news| matches!(news, News::Departed { .. }));
}

#[test]
fn bigger_hold_and_tanks_are_sold_once() {
    let mut world = at_the_dock(Drive::Methane);
    let (ship, module) = (world.ships[YOLO].id, world.ships[MODULE].id);
    let upgrade = |ship, what| Command::Upgrade { ship, what };
    assert_eq!(send(&mut world, upgrade(module, Upgrade::Hold)), Err(Refusal::WrongShip));
    for what in [Upgrade::Hold, Upgrade::Tank] {
        let before = world.prospectors[0].money;
        send(&mut world, upgrade(ship, what)).unwrap();
        assert_eq!(before - world.prospectors[0].money, upgrade_price(what));
        assert_eq!(send(&mut world, upgrade(ship, what)), Err(Refusal::Nothing));
    }
    let fitted = &world.ships[YOLO];
    assert_eq!(fitted.room(), Mass::tons(30));
    assert_eq!(fitted.dry_mass(), HARVESTER_DRY + Mass::kg(2250));
    send(&mut world, Command::Refuel { ship, mass: Mass::tons(100) }).unwrap();
    assert_eq!(world.ships[YOLO].propellant, Mass::tons(75));
    world.ships[YOLO].location = world.ships[MODULE].location.clone();
    assert_eq!(send(&mut world, upgrade(ship, Upgrade::Hold)), Err(Refusal::NotOnCeres));
}

#[test]
fn full_bigger_hold_from_afar_needs_bigger_tanks() {
    let need = |tank| {
        let mut world = world();
        fill_store(&mut world);
        world.ships[YOLO].upgrades = Upgrades { hold: true, tank };
        let job = Order::Mine {
            rock: metal_rock(&world),
            good: Good::Iron,
            amount: Mass::tons(30),
            deliver: Depot::Ceres,
        };
        order(&mut world, YOLO, job, false);
        let events =
            run_until(&mut world, 60, |news| matches!(news, News::Sold { .. } | News::Failed { .. }));
        events.iter().any(|event| matches!(event.news, News::Sold { .. }))
    };
    assert!(need(true));
    assert!(!need(false), "в обычные баки столько горючего не входит");
}

#[test]
fn old_ships_open_without_the_new_equipment() {
    let mut world = world();
    order(&mut world, YOLO, Order::Fly { to: Destination::Ceres }, false);
    run_until(&mut world, 1, |news| matches!(news, News::Departed { .. }));
    let mut json = serde_json::to_value(&world).unwrap();
    let ship = json["ships"][YOLO].as_object_mut().unwrap();
    for name in ["spare", "upgrades"] {
        ship.remove(name).unwrap();
    }
    ship["task"].as_object_mut().unwrap().remove("drive").unwrap();
    let leg = ship["location"]["Flying"].as_object_mut().unwrap();
    for name in ["burn", "origin", "brake"] {
        leg.remove(name).unwrap();
    }
    let old: World = serde_json::from_value(json).unwrap();
    assert_eq!(old.turn_back(ME, old.ships[YOLO].id), None, "откуда он вылетел, неизвестно");
}
