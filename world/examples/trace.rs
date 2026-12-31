//! Показывает партию бота: события одного мира подряд. Нужен, когда бот ведёт себя странно.
//!
//! Запуск: `cargo run --release -p asteroid-harvest-world --example trace мир суток сырьё [ion]`
//! Пример: `cargo run --release -p asteroid-harvest-world --example trace 0 120 Nickel`

#[path = "../tests/bot/mod.rs"]
mod bot;

use bot::{ME, Sensible};
use world::{DAY, Drive, Good, HOUR, World};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [seed, days, goal, rest @ ..] = args.as_slice() else {
        panic!("нужны мир, сутки и сырьё")
    };
    let drive = if rest.iter().any(|arg| arg == "ion") { Drive::Ion } else { Drive::Methane };
    let goal = Good::ALL.into_iter().find(|good| format!("{good:?}") == *goal).expect("такого сырья нет");
    let mut world = World::new(seed.parse().expect("мир – число"));
    let mut bot = Sensible { goal, drive };
    while world.time() < days.parse::<i64>().expect("сутки – число") * DAY && world.view(ME).alive
    {
        let view = world.view(ME);
        bot.act(&mut world, &view);
        for _ in 0..6 * HOUR {
            world.tick();
        }
        for event in world.take_events() {
            println!("{:>4} {:?}", event.time / DAY, event.news);
        }
    }
    let view = world.view(ME);
    println!("деньги {}, склад {:?}", view.money, view.module().report.hold);
    for ship in &view.ships {
        println!("{} на связи {}: {:?}", ship.name, ship.in_touch, ship.report);
    }
}
