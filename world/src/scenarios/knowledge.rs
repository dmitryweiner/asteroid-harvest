use super::*;
use crate::balance::*;

/// Подменяет запись о железном астероиде: видели `days` суток назад, в дрейфе ошиблись на `error` мм/с.
fn stale_chart(world: &mut World, days: i64, error: i64) -> RockId {
    let id = metal_rock(world);
    let seen = world.time - days * DAY;
    let place = world.rock(id).unwrap().position(seen);
    let drift = world.rock(id).unwrap().drift_mm_s() + error;
    let chart = world.prospectors[0].charts.iter_mut().find(|chart| chart.rock == id).unwrap();
    (chart.seen, chart.place, chart.drift, chart.drift_error) = (seen, place, drift, error.abs());
    id
}

fn real_place(world: &World, id: RockId) -> Point {
    world.rock(id).unwrap().position(world.time)
}

#[test]
fn at_first_the_prospector_knows_places_but_not_contents() {
    let world = World::new(3);
    let view = world.view(ME);
    assert_eq!(view.rocks.len(), ROCK_COUNT);
    let known = view.rocks.iter().filter(|rock| rock.chart.kind.is_some()).count();
    assert_eq!(known, 1, "известен только собственный астероид");
    for rock in &view.rocks {
        let miss = real_place(&world, rock.chart.rock).distance(rock.place);
        assert!(miss <= rock.radius + 1000, "{miss} {}", rock.radius);
    }
}

#[test]
fn search_area_grows_with_time() {
    let mut world = World::new(3);
    let id = metal_rock(&world);
    let before = world.view(ME).rock(id).unwrap().radius;
    run_days(&mut world, 10);
    let after = world.view(ME).rock(id).unwrap().radius;
    assert_eq!(after - before, CATALOGUE_DRIFT_ERROR * 10 * DAY / 1000);
}

#[test]
fn harvester_searches_for_a_rock_that_moved_away() {
    let mut world = world();
    let id = stale_chart(&mut world, 50, 5_000);
    order(&mut world, YOLO, Order::Fly { to: Destination::Rock(id) }, false);
    run_until(&mut world, 20, |news| matches!(news, News::Searching { .. }));
    let started = world.time;
    run_until(&mut world, 3, |news| matches!(news, News::Done { .. }));
    // Ошибка 5 м/с за 56 суток – 24 тысячи км, чуть больше суток поиска.
    let took = world.time - started;
    assert!((DAY..2 * DAY).contains(&took), "{took}");
    let rock = world.view(ME).rock(id).cloned().unwrap();
    assert_eq!(rock.chart.kind, Some(RockKind::Metal));
    assert!(rock.chart.deposit.is_some() && rock.radius < 1000);
}

#[test]
fn harvester_gives_up_when_the_chart_is_too_old() {
    let mut world = world();
    let rock = stale_chart(&mut world, 200, 10_000);
    let job = Order::Mine { rock, good: Good::Iron, amount: Mass::tons(5), deliver: Depot::Home };
    order(&mut world, YOLO, job, true);
    let events =
        run_until(&mut world, 20, |news| matches!(news, News::Failed { why: Failure::RockNotFound, .. }));
    assert!(events.iter().any(|event| matches!(event.news, News::RepeatStopped { .. })));
    assert!(matches!(world.ships[YOLO].place(), Some(Place::Void(_))));
    // И всё-таки может вернуться домой: горючее на обратный путь было.
    order(&mut world, YOLO, Order::Fly { to: Destination::Home }, false);
    run_until(&mut world, 20, |news| matches!(news, News::Done { .. }));
    assert!(world.is_home(YOLO));
}

#[test]
fn telescope_refreshes_the_place_and_spectrum_tells_the_kind() {
    let mut world = world();
    let id = stale_chart(&mut world, 200, 10_000);
    world.execute(ME, Command::Observe(Look::Visible(id))).unwrap();
    run_until(&mut world, 1, |news| matches!(news, News::RockSeen { .. }));
    assert_eq!(world.time, LOOK_VISIBLE);
    let rock = world.view(ME).rock(id).cloned().unwrap();
    assert!(real_place(&world, id).distance(rock.place) < 1000);
    assert_eq!(rock.chart.kind, None);

    world.execute(ME, Command::Observe(Look::Spectrum(id))).unwrap();
    let kind = RockKind::Metal;
    run_until(&mut world, 1, |news| *news == News::SpectrumTaken { rock: id, kind });
    let chart = world.view(ME).rock(id).cloned().unwrap().chart;
    assert_eq!((chart.kind, chart.deposit), (Some(kind), None));
}

#[test]
fn spectrum_needs_a_close_target() {
    let mut world = world();
    let here = world.ship_position(MODULE);
    let far = world.rocks.iter().find(|rock| rock.position(0).distance(here) > SPECTRUM_RANGE).unwrap().id;
    assert_eq!(world.execute(ME, Command::Observe(Look::Spectrum(far))), Err(Refusal::TooFar));
    assert_eq!(world.execute(ME, Command::Observe(Look::Visible(RockId(1)))), Err(Refusal::UnknownRock));
}

#[test]
fn survey_finds_newcomers_and_the_telescope_notices_the_gone() {
    let mut world = world();
    let lost = world.prospectors[0].charts.pop().unwrap().rock;
    let here = world.ship_position(MODULE);
    let near = world.rock(lost).unwrap().position(0).distance(here) <= SURVEY_RANGE;
    world.execute(ME, Command::Observe(Look::Survey)).unwrap();
    run_until(&mut world, 3, |news| matches!(news, News::Surveyed { found } if (*found == 1) == near));

    let gone = metal_rock(&world);
    world.rocks.remove(1);
    world.execute(ME, Command::Observe(Look::Visible(gone))).unwrap();
    run_until(&mut world, 1, |news| *news == News::RockGone { rock: gone });
    assert!(world.view(ME).rock(gone).is_none());
}

#[test]
fn thermal_telescope_finds_the_silent_harvester() {
    let mut world = world();
    order(&mut world, YOLO, Order::Fly { to: Destination::Ceres }, false);
    run_days(&mut world, 1);
    world.break_node(YOLO, Node::Transmitter);
    run_days(&mut world, 14);
    let ship = world.ships[YOLO].id;
    let view = world.view(ME);
    let lost = view.ship(ship).unwrap();
    assert!(!lost.in_touch && matches!(lost.report.location, Location::Flying(_)));
    let silent_since = lost.report.time;

    world.execute(ME, Command::Observe(Look::Thermal(ship))).unwrap();
    run_until(&mut world, 1, |news| *news == News::HeatSeen { ship, warm: true });
    let report = world.view(ME).ship(ship).unwrap().report.clone();
    assert_eq!(report.location, Location::At(Place::Ceres));
    assert_eq!(report.time, silent_since, "место уточнили, но связи по-прежнему нет");
}

#[test]
fn silent_ship_cannot_be_estimated() {
    let mut world = world();
    order(&mut world, YOLO, Order::Fly { to: Destination::Ceres }, false);
    run_days(&mut world, 1);
    let ship = world.ships[YOLO].id;
    let home = Order::Fly { to: Destination::Home };
    assert!(world.estimate(ME, ship, &home).is_some());
    world.break_node(YOLO, Node::Transmitter);
    assert!(world.estimate(ME, ship, &home).is_none());
}

#[test]
fn radar_sees_what_is_really_near() {
    let mut world = world();
    let kinds = |world: &World| world.view(ME).radar.iter().map(|echo| echo.what).collect::<Vec<_>>();
    let (home, yolo) = (EchoKind::Rock(home_rock(&world)), EchoKind::Ship(world.ships[YOLO].id));
    assert_eq!(kinds(&world), [home, yolo], "до остальных камней сотни тысяч километров");

    order(&mut world, YOLO, Order::Fly { to: Destination::Ceres }, false);
    for _ in 0..HOUR {
        world.tick();
    }
    // Передатчик молчит, но радару это всё равно.
    world.break_node(YOLO, Node::Transmitter);
    assert_eq!(kinds(&world), [home, yolo]);
    run_days(&mut world, 1);
    assert_eq!(kinds(&world), [home]);
}

#[test]
fn neighbour_shows_up_on_the_radar_shortly_before_arrival() {
    let mut world = world();
    world.ships[MODULE].hold[Good::Oxygen] = BREATH_PER_DAY.part(20, 1);
    world.execute(ME, Command::CallForHelp).unwrap();
    let coming = |world: &World| world.view(ME).radar.iter().any(|echo| echo.what == EchoKind::Neighbour);
    run_days(&mut world, 6);
    assert!(!coming(&world));
    for _ in 0..DAY - HOUR {
        world.tick();
    }
    assert!(coming(&world));
}

#[test]
fn rock_under_the_ship_is_always_seen_right_now() {
    let mut world = world();
    let home = home_rock(&world);
    let job = Order::Mine { rock: home, good: Good::Water, amount: Mass::tons(20), deliver: Depot::Home };
    order(&mut world, YOLO, job, false);
    for _ in 0..3 * HOUR / 17 {
        (0..17).for_each(|_| world.tick());
        let chart = world.view(ME).rock(home).unwrap().chart.clone();
        assert_eq!(chart.seen, world.time);
        assert_eq!(chart.deposit.as_ref(), Some(&world.rock(home).unwrap().deposit));
    }
    // Улетели оба – и время пошло. Комбайн первым: модуль увезёт горючее с собой.
    fill_store(&mut world);
    order(&mut world, YOLO, Order::Fly { to: Destination::Ceres }, false);
    world.tick();
    order(&mut world, MODULE, Order::Fly { to: Destination::Ceres }, false);
    world.tick();
    let left = world.time;
    (0..2 * HOUR).for_each(|_| world.tick());
    assert_eq!(world.view(ME).rock(home).unwrap().chart.seen, left);
}

#[test]
fn ship_is_exactly_where_its_rock_is() {
    let mut world = World::new(812);
    let home = home_rock(&world);
    for _ in 0..2 * HOUR {
        world.tick();
        let view = world.view(ME);
        assert_eq!(view.module().place, view.rock(home).unwrap().place, "{}", world.time);
    }
}

#[test]
fn an_hour_is_enough_to_admire_a_planet() {
    let mut world = world();
    for body in Body::ALL {
        let start = world.time();
        world.execute(ME, Command::Observe(Look::Body(body))).unwrap();
        run_until(&mut world, 1, |news| *news == News::BodySeen { body });
        assert_eq!(world.time() - start, LOOK_BODY);
        assert!(world.view(ME).base.telescope.is_none());
    }
}
