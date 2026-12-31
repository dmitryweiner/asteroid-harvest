//! Таблица для настройки баланса: сколько бот зарабатывает на каждом сырье в разных мирах.
//!
//! Запуск: `cargo run --release -p asteroid-harvest-world --example balance [миров] [суток] [ion]`
//! С `ion` бот ставит комбайнам ионные двигатели, как только хватает денег. Двигатель он считает расходом.
//! Пример: `cargo run --release -p asteroid-harvest-world --example balance 10 360`

#[path = "../tests/bot/mod.rs"]
mod bot;

use bot::{Sensible, lazy, play};
use world::{Drive, Good};

fn main() {
    let (ion, numbers): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|arg| arg == "ion");
    let drive = if ion.is_empty() { Drive::Methane } else { Drive::Ion };
    let mut args = numbers.into_iter().map(|arg| arg.parse::<i64>().expect("нужно число"));
    let worlds = args.next().unwrap_or(6) as u64;
    let days = args.next().unwrap_or(180);
    let goals = [Good::Iron, Good::Nickel, Good::Hydrocarbons, Good::Methane, Good::Water];
    println!(
        "Заработано за {days} сут, тыс. кр (рейсов/поломок/нападений); † – задохнулся, ☠ – убили пираты"
    );
    println!("{:>5}  {}", "мир", goals.map(|good| format!("{:>18}", format!("{good:?}"))).join(""));
    let rows: Vec<Vec<String>> = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..worlds)
            .map(|seed| {
                scope.spawn(move || {
                    let mut row: Vec<String> = goals
                        .iter()
                        .map(|goal| {
                            let mut bot = Sensible { goal: *goal, drive };
                            let result = play(seed, days, |world, view| bot.act(world, view));
                            let mark = match (result.alive, result.killed) {
                                (true, _) => "",
                                (_, true) => "☠",
                                _ => "†",
                            };
                            let money = result.earned as f64 / 1000.0;
                            format!(
                                "{mark}{money:.0} ({}/{}/{})",
                                result.trips, result.breakdowns, result.raids
                            )
                        })
                        .collect();
                    row.push(format!("ленивый: {}", play(seed, days, lazy).days));
                    row
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().expect("бот не должен падать")).collect()
    });
    for (seed, row) in rows.iter().enumerate() {
        println!("{seed:>5}  {}", row.iter().map(|cell| format!("{cell:>18}")).collect::<String>());
    }
}
