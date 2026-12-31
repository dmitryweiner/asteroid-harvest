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
