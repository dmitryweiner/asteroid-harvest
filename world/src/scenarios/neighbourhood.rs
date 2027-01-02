//! Соседи: как живут, просят, дают в долг и возвращают.

use super::*;
use crate::balance::*;

/// Оживлённый мир, где пиратов нет ни для кого, а баки не текут раньше времени.
fn lively() -> (World, ProspectorId) {
    let mut world = world();
    world.enliven();
    for who in &mut world.prospectors {
        who.danger.quiet_until = Some(i64::MAX);
    }
    (world, ProspectorId(1))
}

fn store(world: &mut World, who: ProspectorId) -> &mut Stock {
    let home = world.module_index(who);
    &mut world.ships[home].hold
}

fn rich(world: &mut World, who: ProspectorId) {
    let hold = store(world, who);
    hold[Good::Methane] = Mass::tons(40);
    hold[Good::Oxygen] = Mass::tons(170);
    hold[Good::Water] = Mass::tons(60);
}

fn said(news: &News, by: ProspectorId, wanted: impl Fn(&Gossip) -> bool) -> bool {
    matches!(news, News::Neighbour { who, what } if *who == by && wanted(what))
}

fn owed(world: &World, lender: ProspectorId, borrower: ProspectorId) -> Mass {
    world
        .debts
        .iter()
        .filter(|debt| (debt.lender, debt.borrower) == (lender, borrower))
        .map(|debt| debt.mass)
        .sum()
}

#[test]
fn neighbours_settle_a_week_away_and_say_hello() {
    for seed in 0..20 {
        let mut world = World::new(seed);
        let home = world.ship_position(MODULE);
        world.enliven();
        let view = world.view(ME);
        assert!((2..=3).contains(&view.neighbours.len()));
        let mut personas: Vec<usize> = view.neighbours.iter().map(|one| one.persona).collect();
        personas.dedup();
        assert_eq!(personas.len(), view.neighbours.len(), "все разные");
        for one in &view.neighbours {
            let days = crate::flight::travel_time(one.place.distance(home)) / DAY;
            assert!((4..=8).contains(&days), "{days}");
            assert!(one.alive && one.trusts && !one.silent && one.harvesters.len() == 1);
        }
        assert_eq!(view.ships.len(), 2, "чужие корабли – не свои");
        let events = run_days(&mut world, 1);
        let hello = |event: &&Event| matches!(event.news, News::Neighbour { what: Gossip::Hello, .. });
        assert_eq!(events.iter().filter(hello).count(), view.neighbours.len());
        assert!(events.iter().all(|event| event.owner == ME), "чужих новостей игрок не читает");
    }
}

#[test]
fn they_do_not_drift_away() {
    let (mut world, _) = lively();
    store(&mut world, ME)[Good::Oxygen] = Mass::tons(40);
    let before: Vec<i64> = distances(&world);
    run_days(&mut world, 60);
    for (before, after) in before.into_iter().zip(distances(&world)) {
        assert!((after - before).abs() < 35_000_000, "{before} {after}");
    }
}

fn distances(world: &World) -> Vec<i64> {
    let view = world.view(ME);
    view.neighbours.iter().map(|one| one.place.distance(view.module().place)).collect()
}

#[test]
fn lively_world_is_still_deterministic_and_survives_a_save() {
    let grown = || {
        let mut world = World::new(5);
        world.enliven();
        run_days(&mut world, 20);
        world
    };
    let mut world = grown();
    assert_eq!(world, grown());
    let mut loaded: World = serde_json::from_str(&serde_json::to_string(&world).unwrap()).unwrap();
    run_days(&mut world, 5);
    run_days(&mut loaded, 5);
    assert_eq!(world, loaded);
}

#[test]
fn neighbour_lends_water_and_gets_it_back() {
    let (mut world, friend) = lively();
    rich(&mut world, friend);
    rich(&mut world, ME);
    let before = world.ships[MODULE].hold[Good::Water];
    let ask = |mass| Command::Borrow { from: friend, aid: Aid::Water, mass };
    world.execute(ME, ask(Mass::tons(5))).unwrap();
    assert_eq!(world.execute(ME, ask(Mass::tons(5))), Err(Refusal::AlreadyCalled));
    let events =
        run_until(&mut world, 12, |news| said(news, friend, |what| matches!(what, Gossip::Brought { .. })));
    let promised = events.iter().find_map(|event| match event.news {
        News::Neighbour { what: Gossip::Sends { arrive, .. }, .. } => Some(arrive),
        _ => None,
    });
    assert!((world.time - promised.unwrap()).abs() < HOUR, "прилетел, когда обещал");
    assert_eq!(world.ships[MODULE].hold[Good::Water] - before, Mass::tons(5));
    assert_eq!(owed(&world, friend, ME), Mass::tons(5));
    assert_eq!(world.view(ME).neighbour(friend).unwrap().owed.len(), 1);

    let back = Order::Deliver { to: friend, aid: Aid::Water, mass: Mass::tons(5) };
    order(&mut world, YOLO, back, false);
    run_until(&mut world, 30, |news| matches!(news, News::Done { .. }));
    assert!(world.debts.is_empty(), "{:?}", world.debts);
    assert!(world.is_home(YOLO));
}

#[test]
fn neighbour_keeps_enough_for_himself() {
    let (mut world, friend) = lively();
    let hold = store(&mut world, friend);
    hold[Good::Water] = KEEP_WATER;
    hold[Good::Methane] = Mass::ZERO;
    hold[Good::Oxygen] = BREATH_PER_DAY.part(KEEP_BREATH_DAYS, 1);
    for aid in Aid::ALL {
        let ask = Command::Borrow { from: friend, aid, mass: Mass::kg(100) };
        assert_eq!(world.execute(ME, ask), Err(Refusal::NeighbourPoor), "{aid:?}");
    }
}

#[test]
fn overdue_debt_closes_the_credit_until_it_is_paid() {
    let (mut world, friend) = lively();
    rich(&mut world, friend);
    rich(&mut world, ME);
    world.debts.push(Debt {
        lender: friend,
        borrower: ME,
        aid: Aid::Fuel,
        mass: Mass::tons(3),
        due: world.time + 2 * DAY,
    });
    run_until(&mut world, 4, |news| said(news, friend, |what| matches!(what, Gossip::Reminds { .. })));
    let ask = Command::Borrow { from: friend, aid: Aid::Water, mass: Mass::tons(1) };
    assert_eq!(world.execute(ME, ask.clone()), Err(Refusal::NoTrust));
    assert!(!world.view(ME).neighbour(friend).unwrap().trusts);
    let pay = Order::Deliver { to: friend, aid: Aid::Fuel, mass: Mass::tons(3) };
    order(&mut world, YOLO, pay, false);
    run_until(&mut world, 12, |news| matches!(news, News::AidGiven { .. }));
    assert!(world.view(ME).neighbour(friend).unwrap().trusts);
}

/// Сосед без воды и с воздухом на месяц, его комбайн далеко.
fn in_need() -> (World, ProspectorId) {
    let (mut world, friend) = lively();
    rich(&mut world, ME);
    let hold = store(&mut world, friend);
    hold[Good::Water] = Mass::ZERO;
    hold[Good::Methane] = Mass::ZERO;
    hold[Good::Oxygen] = BREATH_PER_DAY.part(30, 1);
    let index = world.ships.iter().position(|ship| ship.owner == friend && ship.kind == ShipKind::Harvester);
    world.ships.remove(index.unwrap());
    (world, friend)
}

fn wait_for_a_request(world: &mut World, friend: ProspectorId) -> Request {
    run_until(world, 2, |news| said(news, friend, |what| matches!(what, Gossip::Asks(_))));
    world.view(ME).neighbour(friend).unwrap().request.unwrap()
}

#[test]
fn help_saves_the_neighbour_and_he_pays_back() {
    let (mut world, friend) = in_need();
    let request = wait_for_a_request(&mut world, friend);
    let help = Order::Deliver { to: friend, aid: request.aid, mass: request.mass };
    order(&mut world, YOLO, help, false);
    run_until(&mut world, 12, |news| said(news, friend, |what| matches!(what, Gossip::Thanks { .. })));
    assert_eq!(world.view(ME).neighbour(friend).unwrap().request, None);
    assert_eq!(owed(&world, ME, friend), request.mass);
    run_days(&mut world, 30);
    assert!(world.prospectors[friend.0 as usize].alive, "без помощи он бы уже не дышал");

    // Разбогател и возвращает сам.
    rich(&mut world, friend);
    let home = world.ships[world.module_index(friend)].place().unwrap();
    world.add_ship(friend, ShipKind::Harvester, "BRR007".into(), home);
    run_until(&mut world, 12, |news| said(news, friend, |what| matches!(what, Gossip::Repaid { .. })));
    assert!(world.debts.is_empty());
}

#[test]
fn ignored_neighbours_remember_it_for_a_while() {
    let (mut world, friend) = in_need();
    wait_for_a_request(&mut world, friend);
    world.execute(ME, Command::Decline { who: friend }).unwrap();
    assert_eq!(world.execute(ME, Command::Decline { who: friend }), Err(Refusal::Nothing));
    assert!(world.view(ME).neighbour(friend).unwrap().trusts, "один раз – не обида");
    world.neighbour(friend).unwrap().trust = -1;
    assert!(!world.view(ME).neighbour(friend).unwrap().trusts);
    store(&mut world, friend)[Good::Oxygen] = Mass::tons(50);
    run_days(&mut world, GRUDGE_TIME / DAY + 2);
    assert!(world.view(ME).neighbour(friend).unwrap().trusts);
}

#[test]
fn everybody_hears_when_a_neighbour_dies_and_the_debts_are_gone() {
    let (mut world, friend) = lively();
    world.debts.push(Debt { lender: friend, borrower: ME, aid: Aid::Water, mass: Mass::tons(3), due: 0 });
    store(&mut world, friend)[Good::Oxygen] = Mass::ZERO;
    run_until(&mut world, 1, |news| said(news, friend, |what| *what == Gossip::Died { killed: false }));
    assert!(world.debts.is_empty());
    let view = world.view(ME);
    assert!(view.alive && !view.neighbour(friend).unwrap().alive);
    let ask = Command::Borrow { from: friend, aid: Aid::Water, mass: Mass::tons(1) };
    assert_eq!(world.execute(ME, ask), Err(Refusal::NoAnswer));
    let help = Order::Deliver { to: friend, aid: Aid::Water, mass: Mass::tons(1) };
    rich(&mut world, ME);
    order(&mut world, YOLO, help, false);
    run_until(&mut world, 12, |news| matches!(news, News::Failed { why: Failure::NeighbourGone, .. }));
}

#[test]
fn most_neighbours_outlive_the_first_months() {
    // Дольше и на большем числе миров это показывает `--example neighbours`.
    let survivors = |seed| {
        let mut world = World::new(seed);
        world.enliven();
        store(&mut world, ME)[Good::Oxygen] = Mass::tons(50);
        world.prospectors[0].danger.quiet_until = Some(i64::MAX);
        run_days(&mut world, 120);
        let neighbours = world.view(ME).neighbours;
        (neighbours.iter().filter(|one| one.alive).count(), neighbours.len())
    };
    let counts: Vec<(usize, usize)> = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..5).map(|seed| scope.spawn(move || survivors(seed))).collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    let (alive, all) = counts.iter().fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
    assert!(alive * 10 >= all * 7, "{alive} из {all}");
}

#[test]
fn guests_are_seen_on_the_radar_as_guests() {
    let (mut world, friend) = lively();
    let index = world.ships.iter().position(|ship| ship.owner == friend && ship.kind == ShipKind::Harvester);
    world.ships[index.unwrap()].location = world.ships[MODULE].location.clone();
    assert!(world.view(ME).radar.iter().any(|echo| echo.what == EchoKind::Guest(friend)));
}
