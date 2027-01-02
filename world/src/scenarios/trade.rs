use super::*;
use crate::balance::*;

#[test]
fn everything_raw_can_be_sold() {
    let mut world = world();
    world.ships[YOLO].location = Location::At(Place::Ceres);
    for good in Good::RAW {
        let before = world.prospectors[0].money;
        world.ships[YOLO].hold[good] = Mass::tons(1);
        world.sell(YOLO, good, Mass::tons(1));
        assert_eq!(world.prospectors[0].money - before, 10 * price(good).sell);
    }
}

#[test]
fn prices_go_in_the_agreed_order() {
    let order = [Good::Nickel, Good::Methane, Good::Hydrocarbons, Good::Iron, Good::Water];
    assert!(order.is_sorted_by(|a, b| price(*a).sell > price(*b).sell));
    for good in Good::ALL {
        // Иначе можно разбогатеть, не вставая с кресла.
        assert!(price(good).buy.is_none_or(|buy| buy > price(good).sell));
    }
}

#[test]
fn purchase_waits_on_ceres_until_someone_takes_it() {
    let mut world = world();
    fill_store(&mut world);
    world.prospectors[0].money = 100_000;
    let methane = Purchase::Good(Good::Methane, Mass::tons(2));
    world.execute(ME, Command::Buy(methane)).unwrap();
    world.execute(ME, Command::Buy(Purchase::Part(Node::Drill))).unwrap();
    assert_eq!(world.prospectors[0].money, 100_000 - 14_000 - PART_PRICE);
    run_days(&mut world, 1);
    assert!(!world.prospectors[0].warehouse.is_empty());

    let before = world.ships[MODULE].hold[Good::Methane];
    order(&mut world, YOLO, Order::Collect, false);
    run_until(&mut world, 30, |news| matches!(news, News::Done { .. }));
    assert!(world.prospectors[0].warehouse.is_empty());
    assert_eq!(world.ships[MODULE].parts.count(Node::Drill), 1);
    // 2 т привёз, около пятой части горючего на дорогу до Цереры потратил.
    let gained = world.ships[MODULE].hold[Good::Methane] - before;
    assert!(gained > Mass::ZERO && gained < Mass::tons(2), "{gained:?}");
}

#[test]
fn nobody_sells_on_credit() {
    let mut world = world();
    assert_eq!(world.execute(ME, Command::Buy(Purchase::Harvester)), Err(Refusal::NoMoney));
    let nickel = Purchase::Good(Good::Nickel, Mass::tons(1));
    assert_eq!(world.execute(ME, Command::Buy(nickel)), Err(Refusal::NotForSale));
    assert_eq!(world.prospectors[0].money, FIRST_MONEY);
}

#[test]
fn new_harvester_comes_by_itself_and_introduces_itself() {
    let mut world = world();
    world.prospectors[0].money = HARVESTER_PRICE;
    world.execute(ME, Command::Buy(Purchase::Harvester)).unwrap();
    run_until(&mut world, 14, |news| matches!(news, News::Introduced { .. }));
    let newcomer = world.ships.last().unwrap();
    assert_eq!(newcomer.place(), world.ships[MODULE].place());
    assert!(newcomer.propellant >= NEW_HARVESTER_PROPELLANT);
    let (letters, digits) = newcomer.name.split_at(newcomer.name.len() - 3);
    assert!((3..=4).contains(&letters.len()) && letters.bytes().all(|b| b.is_ascii_uppercase()));
    assert!(digits.bytes().all(|b| b.is_ascii_digit()));
}

#[test]
fn repeated_task_goes_around_and_refuels_on_ceres() {
    let mut world = world();
    fill_store(&mut world);
    world.prospectors[0].money = 100_000;
    let job = Order::Mine {
        rock: metal_rock(&world),
        good: Good::Iron,
        amount: Mass::tons(20),
        deliver: Depot::Ceres,
    };
    order(&mut world, YOLO, job, true);
    run_until(&mut world, 40, |news| matches!(news, News::CycleDone { .. }));
    let events = run_until(&mut world, 60, |news| matches!(news, News::CycleDone { .. }));
    assert!(events.iter().any(|event| matches!(event.news, News::Refueled { paid: 1.., .. })), "{events:?}");
}

#[test]
fn repeated_task_stops_when_the_fuel_runs_out() {
    let mut world = world();
    let job = Order::Mine {
        rock: metal_rock(&world),
        good: Good::Iron,
        amount: Mass::tons(20),
        deliver: Depot::Home,
    };
    order(&mut world, YOLO, job, true);
    let events = run_until(&mut world, 60, |news| matches!(news, News::RepeatStopped { .. }));
    assert!(events.iter().any(|event| matches!(event.news, News::Failed { why: Failure::NoFuel, .. })));
    // Последний кислород комбайн без спроса не забрал.
    assert!(world.ships[MODULE].hold[Good::Oxygen] >= Mass::kg(50));
}

/// На Церере ждут 20 т метана, 5 т железа, два бура и передатчик.
fn with_warehouse() -> World {
    let mut world = world();
    fill_store(&mut world);
    let warehouse = &mut world.prospectors[0].warehouse;
    warehouse.goods[Good::Methane] = Mass::tons(20);
    warehouse.goods[Good::Iron] = Mass::tons(5);
    for node in [Node::Drill, Node::Drill, Node::Transmitter] {
        warehouse.parts.add(node);
    }
    world
}

/// Метан, 2 т, и один бур.
fn little() -> Warehouse {
    let mut pick = Warehouse::default();
    pick.goods[Good::Methane] = Mass::tons(2);
    pick.parts.add(Node::Drill);
    pick
}

#[test]
fn harvester_brings_only_what_was_picked() {
    let mut world = with_warehouse();
    let ship = world.ships[YOLO].id;
    let all = world.estimate(ME, ship, &Order::Collect).unwrap();
    let some = world.estimate(ME, ship, &Order::CollectSome(little())).unwrap();
    assert!(some.duration == all.duration);

    order(&mut world, YOLO, Order::CollectSome(little()), false);
    let events = run_until(&mut world, 30, |news| matches!(news, News::Unloaded { .. }));
    let cargo = events.iter().find_map(|event| match &event.news {
        News::Unloaded { cargo, .. } => Some(cargo.clone()),
        _ => None,
    });
    let cargo = cargo.unwrap();
    assert_eq!((cargo[Good::Methane], cargo.total()), (Mass::tons(2), Mass::tons(2)));
    assert_eq!(world.ships[MODULE].parts.count(Node::Drill), 1);
    let left = &world.prospectors[0].warehouse;
    assert_eq!((left.goods[Good::Methane], left.goods[Good::Iron]), (Mass::tons(18), Mass::tons(5)));
    assert_eq!((left.parts.count(Node::Drill), left.parts.count(Node::Transmitter)), (1, 1));
}

#[test]
fn picked_cargo_that_is_gone_is_not_loaded() {
    let mut world = with_warehouse();
    let mut pick = Warehouse::default();
    pick.goods[Good::Oxygen] = Mass::tons(1);
    world.ships[YOLO].location = Location::At(Place::Ceres);
    order(&mut world, YOLO, Order::CollectSome(pick), false);
    run_until(&mut world, 1, |news| matches!(news, News::Failed { why: Failure::NothingToLoad, .. }));
}

#[test]
fn module_picks_cargo_at_the_dock() {
    let mut world = with_warehouse();
    assert_eq!(world.execute(ME, Command::PickSome(little())), Err(Refusal::NotOnCeres));
    world.ships[MODULE].location = Location::At(Place::Ceres);
    let before = world.ships[MODULE].hold[Good::Methane];
    world.execute(ME, Command::PickSome(little())).unwrap();
    assert_eq!(world.ships[MODULE].hold[Good::Methane] - before, Mass::tons(2));
    assert_eq!(world.ships[MODULE].parts.total(), 1);
    assert_eq!(world.execute(ME, Command::PickSome(Warehouse::default())), Err(Refusal::Nothing));
}

#[test]
fn fuel_goes_back_to_the_store_without_loss() {
    for drive in [Drive::Methane, Drive::Ion] {
        let mut world = world();
        world.ships[YOLO].drive = drive;
        world.ships[MODULE].hold[Good::Water] = Mass::tons(30);
        let before = world.ships[MODULE].hold.clone();
        let ship = world.ships[YOLO].id;
        let drain = |mass| Command::Drain { ship, mass };
        assert_eq!(world.execute(ME, drain(Mass::tons(1))), Err(Refusal::Nothing));
        world.execute(ME, Command::Refuel { ship, mass: Mass::tons(20) }).unwrap();
        world.execute(ME, drain(Mass::tons(5))).unwrap();
        assert_eq!(world.ships[YOLO].propellant, Mass::tons(15));
        world.execute(ME, drain(Mass::tons(50))).unwrap();
        assert!(world.ships[YOLO].propellant.is_zero());
        assert_eq!(world.ships[MODULE].hold, before);
        assert!(world.take_events().iter().any(|event| matches!(event.news, News::Drained { .. })));

        let module = world.ships[MODULE].id;
        let wrong = Command::Drain { ship: module, mass: Mass::tons(1) };
        assert_eq!(world.execute(ME, wrong), Err(Refusal::WrongShip));
        world.ships[YOLO].location = Location::At(Place::Ceres);
        assert_eq!(world.execute(ME, drain(Mass::tons(1))), Err(Refusal::NotTogether));
    }
}

#[test]
fn living_city_pays_more_during_a_promo_and_counts_the_deliveries() {
    let mut world = world();
    world.enliven();
    world.ships[MODULE].hold[Good::Oxygen] = Mass::tons(40);
    let events = run_until(&mut world, 41, |news| matches!(news, News::City(CityNews::Promo(_))));
    let Some(News::City(CityNews::Promo(promo))) = events.last().map(|event| event.news.clone()) else {
        panic!()
    };
    assert_eq!(world.view(ME).promo, Some(promo));
    world.ships[YOLO].location = Location::At(Place::Ceres);
    world.ships[YOLO].hold[promo.good] = Mass::tons(10);
    let before = world.prospectors[0].money;
    world.sell(YOLO, promo.good, Mass::tons(10));
    let usual = price(promo.good).sell * 100;
    assert_eq!(world.prospectors[0].money - before, usual * (100 + promo.percent) / 100);

    let events = run_until(&mut world, 31, |news| matches!(news, News::City(CityNews::Delivered { .. })));
    let Some(News::City(CityNews::Delivered { all, yours })) = events.last().map(|event| event.news.clone())
    else {
        panic!()
    };
    assert_eq!(yours[promo.good], Mass::tons(10));
    assert!(all[Good::Iron] > Mass::tons(3000) && all[promo.good] >= yours[promo.good]);
}

#[test]
fn old_world_comes_to_life_once() {
    let mut world = world();
    let mut json = serde_json::to_value(&world).unwrap();
    json.as_object_mut().unwrap().remove("city").unwrap();
    json["prospectors"][0].as_object_mut().unwrap().remove("delivered").unwrap();
    let mut old: World = serde_json::from_value(json).unwrap();
    for world in [&mut world, &mut old] {
        world.enliven();
    }
    assert_eq!(world, old);
    let again = world.clone();
    world.enliven();
    assert_eq!(world, again);
}
