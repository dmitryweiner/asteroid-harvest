//! Пираты: подлёт, бой, абордаж, откуп и угон.

use super::*;
use crate::balance::*;

/// Крутит время до конца нападения или до гибели.
fn run_raid(world: &mut World, mut act: impl FnMut(&mut World)) -> Vec<Event> {
    let mut events = Vec::new();
    while world.prospectors[0].alive && world.prospectors[0].danger.raid.is_some() {
        world.tick();
        events.extend(world.take_events());
        act(world);
    }
    events
}

fn has(events: &[Event], wanted: impl Fn(&News) -> bool) -> bool {
    events.iter().any(|event| wanted(&event.news))
}

fn guard(world: &mut World, guard: Guard) {
    world.execute(ME, Command::Guard(guard)).unwrap();
}

/// Мир, в котором пираты подлетят через два часа.
fn raided(seed: u64) -> World {
    let mut world = world();
    world.pirate_dice = Some(crate::dice::Dice::new(seed));
    world.start_raid(ME, 2 * HOUR);
    world
}

#[test]
fn black_ship_is_seen_an_hour_before_boarding() {
    let mut world = raided(1);
    guard(&mut world, Guard::Watch);
    let events = run_until(&mut world, 1, |news| matches!(news, News::StrangerSeen { .. }));
    let left = 2 * HOUR - events.last().unwrap().time;
    assert!((55 * MINUTE..65 * MINUTE).contains(&left), "{left}");
    let view = world.view(ME);
    assert!(view.radar.iter().any(|echo| echo.what == EchoKind::Stranger));
    assert_eq!(view.raid.unwrap().phase, RaidPhase::Coasting);
    run_until(&mut world, 1, |news| matches!(news, News::StrangerBrakes { .. }));
    assert_eq!(world.view(ME).raid.unwrap().phase, RaidPhase::Braking);
    run_until(&mut world, 1, |news| matches!(news, News::Boarding { .. }));
    assert_eq!(world.time(), 2 * HOUR);
}

#[test]
fn torch_is_seen_even_without_power() {
    let mut world = raided(1);
    world.ships[MODULE].battery = 0;
    world.ships[MODULE].nodes[Node::Panels as usize].broken = true;
    let events = run_until(&mut world, 1, |news| matches!(news, News::StrangerBrakes { .. }));
    assert!(!has(&events, |news| matches!(news, News::StrangerSeen { .. })));
    assert!(world.view(ME).raid.is_some());
}

#[test]
fn nothing_is_told_before_the_radar_sees() {
    let mut world = raided(1);
    for _ in 0..30 * MINUTE {
        world.tick();
    }
    let view = world.view(ME);
    assert!(view.raid.is_none() && view.radar.iter().all(|echo| echo.what != EchoKind::Stranger));
    assert_eq!(world.execute(ME, Command::Defend(Defence::Laser)), Err(Refusal::NoTarget));
    assert!(world.take_events().is_empty());
}

#[test]
fn weapons_need_range_charge_slugs_and_time() {
    let mut world = raided(1);
    guard(&mut world, Guard::Watch);
    run_until(&mut world, 1, |news| matches!(news, News::StrangerBrakes { .. }));
    let laser = Command::Defend(Defence::Laser);
    let slug = Command::Defend(Defence::Slug);
    assert_eq!(world.execute(ME, laser.clone()), Err(Refusal::OutOfRange));
    while world.view(ME).raid.unwrap().distance > 90_000 {
        world.tick();
    }
    let charge = world.ships[MODULE].battery;
    world.execute(ME, laser.clone()).unwrap();
    assert_eq!(world.ships[MODULE].battery, charge - LASER_ENERGY);
    assert!(
        has(&world.take_events(), |news| matches!(news, News::Lasers { shots: 2, .. })),
        "и комбайн дома"
    );
    assert_eq!(world.execute(ME, laser.clone()), Err(Refusal::NotReady));
    assert_eq!(world.execute(ME, slug.clone()), Err(Refusal::OutOfRange));
    while world.view(ME).raid.unwrap().distance > 40_000 {
        world.tick();
    }
    world.execute(ME, slug.clone()).unwrap();
    assert_eq!(world.view(ME).base.slugs, FIRST_SLUGS - 1);
    assert_eq!(world.execute(ME, slug.clone()), Err(Refusal::NotReady));
    world.ships[MODULE].base.as_mut().unwrap().slugs = 0;
    for _ in 0..GUN_RELOAD {
        world.tick();
    }
    assert_eq!(world.execute(ME, slug), Err(Refusal::NoSlugs));
    for index in [MODULE, YOLO] {
        world.ships[index].battery = LASER_ENERGY / 2;
    }
    for _ in 0..LASER_COOLING {
        world.tick();
    }
    assert_eq!(world.execute(ME, laser), Err(Refusal::NoPower));
}

#[test]
fn cargo_buys_peace_but_the_rumour_spreads() {
    let mut world = raided(1);
    world.ships[MODULE].hold[Good::Nickel] = Mass::tons(3);
    let oxygen = world.ships[MODULE].hold[Good::Oxygen];
    guard(&mut world, Guard::Yield);
    let events = run_raid(&mut world, |_| {});
    let Some(News::Yielded { cargo }) =
        events.iter().map(|event| &event.news).find(|news| matches!(news, News::Yielded { .. }))
    else {
        panic!("{events:#?}")
    };
    assert_eq!(cargo[Good::Nickel], Mass::tons(3));
    assert!(world.ships[MODULE].hold[Good::Nickel].is_zero());
    assert!((oxygen - world.ships[MODULE].hold[Good::Oxygen]).whole_kg() < 1, "воздух не трогают");
    assert!(world.prospectors[0].alive);
    assert!(!has(&events, |news| matches!(
        news,
        News::Lasers { .. } | News::Slug { .. } | News::TheyHit { .. }
    )));
}

#[test]
fn module_can_fly_away() {
    let mut world = raided(1);
    guard(&mut world, Guard::Watch);
    run_until(&mut world, 1, |news| matches!(news, News::StrangerBrakes { .. }));
    order(&mut world, MODULE, Order::Fly { to: Destination::Ceres }, false);
    let events = run_raid(&mut world, |_| {});
    assert!(has(&events, |news| *news == News::RaidOutrun));
}

#[test]
fn survey_finds_a_cold_rock_days_before() {
    let mut world = world();
    world.start_raid(ME, 5 * DAY);
    world.execute(ME, Command::Observe(Look::Survey)).unwrap();
    let events = run_until(&mut world, 3, |news| matches!(news, News::Surveyed { .. }));
    let warned = events.iter().find_map(|event| match event.news {
        News::ColdRock { arrive } => Some(arrive - event.time),
        _ => None,
    });
    assert!(warned.unwrap() > 2 * DAY);
    // Теперь огонь можно разрешить заранее.
    world.execute(ME, Command::Defend(Defence::Confirm)).unwrap();
}

/// Что говорят пираты и пушки, по порядку.
fn talk(events: &[Event]) -> Vec<News> {
    let spoken = events.iter().map(|event| &event.news).filter(|news| {
        matches!(
            news,
            News::Threat(_) | News::HoldingFire { .. } | News::GaveUp | News::StrangerBrakes { .. }
        )
    });
    spoken.cloned().collect()
}

#[test]
fn guns_hold_fire_until_they_give_up() {
    let mut world = raided(1);
    let events = run_until(&mut world, 1, |news| matches!(news, News::Lasers { .. }));
    let arrive = 2 * HOUR;
    assert_eq!(
        talk(&events)[..7],
        [
            News::StrangerBrakes { arrive },
            News::Threat(Threat::Demand),
            News::HoldingFire { step: 0 },
            News::Threat(Threat::Hurry),
            News::HoldingFire { step: 1 },
            News::HoldingFire { step: 2 },
            News::GaveUp,
        ]
    );
    // Валенок падает один раз.
    let rest = run_raid(&mut world, |_| {});
    assert!(!has(&rest, |news| matches!(news, News::GaveUp | News::HoldingFire { .. })));
}

#[test]
fn guns_do_not_doubt_when_allowed_or_told_to_wait() {
    let doubts = |news: &News| matches!(news, News::GaveUp | News::HoldingFire { .. });
    let mut world = raided(1);
    run_until(&mut world, 1, |news| matches!(news, News::StrangerBrakes { .. }));
    world.execute(ME, Command::Defend(Defence::Confirm)).unwrap();
    let events = run_raid(&mut world, |_| {});
    assert!(has(&events, |news| matches!(news, News::Lasers { .. })) && !has(&events, doubts));

    let mut world = raided(1);
    guard(&mut world, Guard::Watch);
    assert!(!has(&run_raid(&mut world, |_| {}), doubts));
}

#[test]
fn pirates_answer_the_first_hit_and_say_goodbye() {
    let (mut hurt, mut fled) = (0, 0);
    for seed in 0..20 {
        let mut world = raided(seed);
        let events = run_raid(&mut world, watch);
        let count = |wanted: News| events.iter().filter(|event| event.news == wanted).count();
        assert!(count(News::Threat(Threat::Hurt)) <= 1);
        // Попадание могло разбить передатчик, тогда последних слов не слышно.
        assert!(count(News::Threat(Threat::Flee)) <= count(News::RaidFled));
        let boarded = events.iter().filter(|event| matches!(event.news, News::Boarding { .. })).count();
        assert!(count(News::Threat(Threat::Hatch)) <= boarded);
        hurt += count(News::Threat(Threat::Hurt));
        fled += count(News::Threat(Threat::Flee));
    }
    assert!(hurt > 10 && fled > 10, "{hurt} {fled}");
}

#[test]
fn threats_are_not_heard_without_a_transmitter() {
    let mut world = raided(1);
    world.ships[MODULE].nodes[Node::Transmitter as usize].broken = true;
    let events = run_raid(&mut world, |_| {});
    assert!(has(&events, |news| matches!(news, News::StrangerBrakes { .. })));
    assert!(!has(&events, |news| matches!(news, News::Threat(_))));
}

/// Чем кончаются нападения: доли погибших и ограбленных в процентах и сломанные узлы на сотню боёв.
fn odds(fights: u64, prepare: impl Fn(&mut World), act: impl Fn(&mut World)) -> (f64, f64, f64) {
    let mut count = [0.0; 3];
    for seed in 0..fights {
        let mut world = raided(seed);
        // Пока не видно, ничего не происходит: незачем и считать.
        world.prospectors[0].danger.raid = None;
        world.start_raid(ME, 62 * MINUTE);
        prepare(&mut world);
        let events = run_raid(&mut world, &act);
        for event in &events {
            match event.news {
                News::Killed => count[0] += 1.0,
                News::Plundered { .. } => count[1] += 1.0,
                News::TheyHit { .. } | News::HitOurselves { .. } => count[2] += 1.0,
                _ => {}
            }
        }
    }
    count.map(|count| count * 100.0 / fights as f64).into()
}

fn disarm(world: &mut World) {
    world.ships[MODULE].base.as_mut().unwrap().slugs = 0;
    world.ships.truncate(1);
    world.ships[MODULE].battery = LASER_ENERGY / 2;
    world.ships[MODULE].nodes[Node::Panels as usize].broken = true;
}

/// Старатель у пульта: разрешает огонь, а если пираты уже режут люк, стреляет в упор.
fn watch(world: &mut World) {
    // Смотреть на пульт каждую секунду незачем.
    if world.time() % 20 != 0 {
        return;
    }
    if world.view(ME).raid.is_some_and(|raid| matches!(raid.phase, RaidPhase::Boarding { .. })) {
        world.execute(ME, Command::Defend(Defence::Slug)).ok();
    }
    if world.view(ME).raid.is_some_and(|raid| !raid.confirmed) {
        world.execute(ME, Command::Defend(Defence::Confirm)).unwrap();
    }
}

#[test]
fn danger_is_what_the_author_chose() {
    const FIGHTS: u64 = 500;
    // Комбайн дома через раз: чаще всего он в рейсе или копает.
    let sometimes_alone = |world: &mut World| {
        if world.pirate_luck(50) {
            world.ships.truncate(1);
        }
    };
    let watched = odds(FIGHTS, sometimes_alone, watch);
    let asleep = odds(FIGHTS, sometimes_alone, |_| {});
    let unarmed = odds(FIGHTS, disarm, |_| {});
    println!(
        "погибли, ограблены, узлов: под присмотром {watched:?}, дежурный {asleep:?}, безоружный {unarmed:?}"
    );
    assert!(watched.0 <= 2.5, "{watched:?}");
    assert!((2.0..=8.0).contains(&asleep.0), "{asleep:?}");
    assert!((25.0..=35.0).contains(&unarmed.0), "{unarmed:?}");
}

#[test]
fn harvester_away_from_home_is_ambushed() {
    let (mut repelled, mut robbed, mut stolen) = (0, 0, 0);
    for seed in 0..60 {
        let mut world = world();
        world.pirate_dice = Some(crate::dice::Dice::new(seed));
        let rock = Place::Rock(metal_rock(&world));
        world.ships[YOLO].location = Location::At(rock);
        world.ships[YOLO].hold[Good::Nickel] = Mass::tons(2);
        let single = seed % 2 == 0;
        if !single {
            world.add_ship(ME, ShipKind::Harvester, "ABC123".into(), Place::Ceres);
        }
        world.start_ambush(ME, YOLO);
        let events = run_until(&mut world, 1, |news| {
            matches!(news, News::AmbushRepelled { .. } | News::Robbed { .. } | News::Stolen { .. })
        });
        assert!(has(&events, |news| matches!(news, News::Ambushed { .. })));
        match &events.last().unwrap().news {
            News::AmbushRepelled { .. } => repelled += 1,
            News::Robbed { .. } => {
                robbed += 1;
                assert!(world.ships[YOLO].hold.is_empty());
            }
            _ => {
                assert!(!single, "единственный комбайн не угоняют");
                assert!(world.ships.iter().all(|ship| ship.name != "YOLO812"));
                stolen += 1;
            }
        }
        world.view(ME);
    }
    assert!(repelled > 20 && robbed > 10 && stolen > 3, "{repelled} {robbed} {stolen}");
}

#[test]
fn harvester_that_left_in_time_is_safe() {
    let mut world = world();
    let rock = Place::Rock(metal_rock(&world));
    world.ships[YOLO].location = Location::At(rock);
    world.ships[YOLO].propellant = Mass::tons(20);
    world.start_ambush(ME, YOLO);
    order(&mut world, YOLO, Order::Fly { to: Destination::Home }, false);
    run_until(&mut world, 1, |news| matches!(news, News::AmbushEscaped { .. }));
}

#[test]
fn nothing_refers_to_a_stolen_harvester() {
    for seed in 0..200 {
        let mut world = world();
        world.pirate_dice = Some(crate::dice::Dice::new(seed));
        let second = world.add_ship(ME, ShipKind::Harvester, "ABC123".into(), Place::Rock(home_rock(&world)));
        world.ships[second].propellant = Mass::tons(40);
        let stolen = world.ships[YOLO].id;
        world.ships[YOLO].location = Location::At(Place::Rock(metal_rock(&world)));
        world.execute(ME, Command::Observe(Look::Thermal(stolen))).unwrap();
        order(&mut world, second, Order::Rescue { ship: stolen, part: None, fuel: Mass::ZERO }, false);
        world.start_ambush(ME, YOLO);
        let events = run_days(&mut world, 1);
        if !has(&events, |news| matches!(news, News::Stolen { .. })) {
            continue;
        }
        assert!(world.ships.iter().all(|ship| ship.task.is_none()));
        assert_eq!(world.execute(ME, Command::Cancel { ship: stolen }), Err(Refusal::UnknownShip));
        let bought = world.add_ship(ME, ShipKind::Harvester, "NEW001".into(), Place::Ceres);
        assert!(world.ships.iter().filter(|ship| ship.id == world.ships[bought].id).count() == 1);
        return;
    }
    panic!("ни разу не угнали");
}

#[test]
fn slugs_are_cast_from_iron() {
    let mut world = world();
    let iron = world.ships[MODULE].hold[Good::Iron];
    world.execute(ME, Command::CastSlugs).unwrap();
    assert_eq!(world.execute(ME, Command::CastSlugs), Err(Refusal::Busy));
    assert_eq!(world.execute(ME, Command::Print(Node::Drill)), Err(Refusal::Busy));
    run_until(&mut world, 2, |news| matches!(news, News::Cast { .. }));
    assert_eq!(world.view(ME).base.slugs, FIRST_SLUGS + CAST_SLUGS);
    assert_eq!(world.ships[MODULE].hold[Good::Iron], iron - CAST_IRON);
    world.ships[MODULE].hold[Good::Iron] = Mass::ZERO;
    assert_eq!(world.execute(ME, Command::CastSlugs), Err(Refusal::NoIron));
}

#[test]
fn raids_come_about_once_in_a_hundred_days() {
    let mut world = world();
    world.prospectors[0].danger.quiet_until = Some(0);
    guard(&mut world, Guard::Watch);
    // Обычное богатство: 20 т метана.
    let mut raids = 0;
    for hour in 1..=2000 * 24 {
        world.time = hour * HOUR;
        world.ships[MODULE].hold[Good::Methane] = Mass::tons(20);
        world.run_pirates(0);
        raids += i64::from(world.prospectors[0].danger.raid.take().is_some());
    }
    assert!((12..=28).contains(&raids), "{raids}");
}

#[test]
fn old_games_get_a_month_of_peace() {
    let mut world = World::new(5);
    let mut save = serde_json::to_value(&world).unwrap();
    // Сохранение, сделанное до появления пиратов.
    save.as_object_mut().unwrap().remove("pirate_dice");
    save["prospectors"][0].as_object_mut().unwrap().remove("danger");
    for field in ["guard", "slugs", "casting"] {
        save["ships"][0]["base"].as_object_mut().unwrap().remove(field);
    }
    save["time"] = (500 * DAY).into();
    world = serde_json::from_value(save).unwrap();
    world.ships[MODULE].hold[Good::Nickel] = Mass::tons(20);
    assert_eq!(world.view(ME).base.slugs, FIRST_SLUGS);
    world.tick();
    assert!(has(&world.take_events(), |news| *news == News::PirateNotice));
    assert_eq!(world.prospectors[0].danger.quiet_until, Some(500 * DAY + 1 + RAID_NOTICE));
}
