//! Баланс: боты играют по 180 суток в нескольких мирах. Подробная таблица – `cargo run --example balance`.

mod bot;

use bot::{Outcome, Sensible, lazy, play};
use world::{Drive, Good};

const DAYS: i64 = 180;
const WORLDS: u64 = 8;
const GOALS: [Good; 4] = [Good::Iron, Good::Nickel, Good::Hydrocarbons, Good::Methane];

/// Результаты по мирам, в каждом – по порядку `GOALS`.
fn sensible_games() -> Vec<Vec<Outcome>> {
    std::thread::scope(|scope| {
        let games: Vec<_> = (0..WORLDS)
            .map(|seed| {
                scope.spawn(move || {
                    let game = |goal| {
                        let mut bot = Sensible { goal, drive: Drive::Methane };
                        play(seed, DAYS, |world, view| bot.act(world, view))
                    };
                    GOALS.map(game).into_iter().collect()
                })
            })
            .collect();
        games.into_iter().map(|game| game.join().unwrap()).collect()
    })
}

#[test]
fn sensible_bot_survives_and_gets_richer_and_no_good_is_always_the_best() {
    let games = sensible_games();
    // Пираты иногда побеждают: бот к пульту почти не подходит.
    let killed = games.iter().flatten().filter(|outcome| outcome.killed).count();
    assert!(killed * 6 <= games.len() * GOALS.len(), "пираты убили {killed}");
    assert!(games.iter().flatten().any(|outcome| outcome.raids > 0));
    let mut best = Vec::new();
    for (seed, outcomes) in games.iter().enumerate() {
        assert!(outcomes.iter().all(|outcome| outcome.alive || outcome.killed), "мир {seed}: {outcomes:?}");
        // Не повезти может с любым сырьём, но не со всеми сразу.
        let profitable = outcomes.iter().filter(|outcome| outcome.earned > 0).count();
        assert!(profitable >= 3, "мир {seed}: {outcomes:?}");
        let winner = (0..GOALS.len()).max_by_key(|goal| outcomes[*goal].earned).unwrap();
        if !best.contains(&winner) {
            best.push(winner);
        }
    }
    assert!(best.len() > 1, "{:?} выгоднее всего в любом мире", GOALS[best[0]]);
}

#[test]
fn lazy_bot_suffocates() {
    for seed in 0..3 {
        let outcome = play(seed, DAYS, lazy);
        assert!(!outcome.alive && (55..=65).contains(&outcome.days), "{outcome:?}");
    }
}
