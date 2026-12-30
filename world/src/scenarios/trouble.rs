use super::*;

fn mine_home_water(world: &World) -> Order {
    Order::Mine { rock: home_rock(world), good: Good::Water, amount: Mass::tons(5), deliver: Depot::Home }
}

#[test]
fn trouble_chain_ends_with_silence() {
    let mut world = world();
    world.ships[MODULE].hold[Good::Water] = Mass::tons(50);
    world.execute(ME, Command::SetProcessor(Processor::Oxygen)).unwrap();
    world.break_node(MODULE, Node::Panels);
    let before = world.ships[MODULE].hold[Good::Oxygen];
    run_until(&mut world, 12, |news| matches!(news, News::BatteryDead { ship } if *ship == ShipId(0)));
    // Без панелей переработчик стоит, а через неделю с лишним садится и батарея.
    assert!(world.ships[MODULE].hold[Good::Oxygen] < before);
    assert!((7..=9).contains(&(world.time / DAY)), "{}", world.time / DAY);
    assert_eq!(world.execute(ME, Command::Buy(Purchase::Part(Node::Panels))), Err(Refusal::NoRadio));

    // Комбайн рядом может поделиться зарядом.
    let (yolo, module) = (world.ships[YOLO].id, world.ships[MODULE].id);
    world.execute(ME, Command::Charge { from: yolo, to: module }).unwrap();
    assert!(world.has_radio(ME));
}

#[test]
fn broken_drill_stops_the_work() {
    let mut world = world();
    let job = mine_home_water(&world);
    order(&mut world, YOLO, job, true);
    run_days(&mut world, 1);
    world.break_node(YOLO, Node::Drill);
    let events = run_until(&mut world, 1, |news| matches!(news, News::Failed { .. }));
    assert!(events.iter().any(|event| matches!(event.news, News::RepeatStopped { .. })));
    assert!(events.iter().any(|event| matches!(event.news, News::Broken { node: Node::Drill, .. })));
}

#[test]
fn repair_needs_a_part_and_resets_wear() {
    let mut world = world();
    let ship = world.ships[YOLO].id;
    let repair = Command::Repair { ship, node: Node::Drill };
    world.break_node(YOLO, Node::Drill);
    assert_eq!(world.execute(ME, repair.clone()), Err(Refusal::NoPart));
    world.ships[MODULE].parts.add(Node::Drill);
    world.execute(ME, repair).unwrap();
    assert!(world.ships[YOLO].works(Node::Drill));
    assert_eq!(world.ships[YOLO].nodes[Node::Drill as usize], Wear::default());
    assert_eq!(world.ships[MODULE].parts.total(), 0);
    let nonsense = Command::Repair { ship, node: Node::Processor };
    assert_eq!(world.execute(ME, nonsense), Err(Refusal::WrongShip));
}

#[test]
fn broken_engine_shows_up_only_before_departure() {
    let mut world = world();
    world.break_node(YOLO, Node::Engine);
    world.take_events();
    let job = mine_home_water(&world);
    order(&mut world, YOLO, job, false);
    run_until(&mut world, 3, |news| matches!(news, News::Done { .. }));
    order(&mut world, YOLO, Order::Fly { to: Destination::Ceres }, false);
    run_until(&mut world, 1, |news| matches!(news, News::Failed { why: Failure::BrokenEngine, .. }));
}

/// Отправляет YOLO812 к железу и ломает там узел.
fn stranded(node: Node) -> World {
    let mut world = world();
    fill_store(&mut world);
    let to = Destination::Rock(metal_rock(&world));
    order(&mut world, YOLO, Order::Fly { to }, false);
    run_until(&mut world, 10, |news| matches!(news, News::Done { .. }));
    run_days(&mut world, 1);
    world.break_node(YOLO, node);
    world
}

#[test]
fn silent_harvester_finishes_its_order_and_says_nothing() {
    let mut world = stranded(Node::Transmitter);
    let since = world.time;
    assert!(run_days(&mut world, 3).is_empty(), "о поломке передатчика никто не сообщает");
    // Приказ отправлен, но никто его не услышал.
    order(&mut world, YOLO, Order::Fly { to: Destination::Home }, false);
    assert_eq!(world.ships[YOLO].task, None);
    let known = world.known(YOLO);
    assert!(since - known.time < HOUR + MINUTE);
    assert!(known.broken.is_empty(), "старатель не знает, что сломалось");
}

#[test]
fn another_harvester_rescues_the_stranded_one() {
    let mut world = stranded(Node::Transmitter);
    let place = world.ships[MODULE].place().unwrap();
    let rescuer = world.add_ship(ME, ShipKind::Harvester, "BRR007".into(), place);
    world.ships[MODULE].parts.add(Node::Transmitter);
    world.ships[YOLO].battery = 0;
    let fuel_before = world.ships[YOLO].propellant;
    let order_help =
        Order::Rescue { ship: world.ships[YOLO].id, part: Some(Node::Transmitter), fuel: Mass::tons(5) };
    order(&mut world, rescuer, order_help, false);
    run_until(&mut world, 20, |news| matches!(news, News::Helped { .. }));
    assert!(world.ships[YOLO].works(Node::Transmitter));
    assert!(world.ships[YOLO].has_power());
    assert!(world.ships[YOLO].propellant - fuel_before > Mass::kg(4999));
    run_until(&mut world, 20, |news| matches!(news, News::Done { .. }));
    assert!(world.is_home(rescuer));
}

#[test]
fn prospector_can_rescue_in_person() {
    let mut world = stranded(Node::Engine);
    world.ships[MODULE].parts.add(Node::Engine);
    let store = &mut world.ships[MODULE].hold;
    store[Good::Methane] = Mass::tons(20);
    store[Good::Oxygen] = Mass::tons(81);
    let to = Destination::Ship(world.ships[YOLO].id);
    order(&mut world, MODULE, Order::Fly { to }, false);
    run_until(&mut world, 10, |news| matches!(news, News::Done { .. }));
    assert!(world.is_home(YOLO));
    let repair = Command::Repair { ship: world.ships[YOLO].id, node: Node::Engine };
    world.execute(ME, repair).unwrap();
    assert!(world.ships[YOLO].works(Node::Engine));
}

#[test]
fn breakdowns_happen_but_not_every_week() {
    let mut broken = 0;
    for seed in 0..12 {
        let mut world = World::new(seed);
        let water = world.rocks[0].id;
        world.rocks[0].deposit[Good::Water] = Mass::tons(100_000);
        let job =
            Order::Mine { rock: water, good: Good::Water, amount: Mass::tons(20), deliver: Depot::Home };
        order(&mut world, YOLO, job, true);
        let events = run_days(&mut world, 90);
        broken += events.iter().filter(|event| matches!(event.news, News::Broken { .. })).count();
    }
    // Бур за 90 суток сломается примерно у половины, остальное реже.
    assert!((3..16).contains(&broken), "{broken}");
}
