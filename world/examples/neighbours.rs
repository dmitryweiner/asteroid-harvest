//! Как живут соседи: сколько раз просят в долг, ссорятся с пиратами и гибнут, пока за игрока играет бот.
//!
//! Запуск: `cargo run --release -p asteroid-harvest-world --example neighbours [миров] [суток]`
//! Пример: `cargo run --release -p asteroid-harvest-world --example neighbours 10 360`

#[path = "../tests/bot/mod.rs"]
mod bot;

use std::collections::BTreeMap;

use bot::{ME, Sensible, play_in};
use world::{DAY, Drive, Good, Gossip, News, World};

fn main() {
    let mut args = std::env::args().skip(1).map(|arg| arg.parse::<i64>().expect("нужно число"));
    let (worlds, days) = (args.next().unwrap_or(10) as u64, args.next().unwrap_or(360));
    for seed in 0..worlds {
        let mut world = World::new(seed);
        world.enliven();
        let neighbours = world.view(ME).neighbours.len();
        let mut bot = Sensible { goal: Good::Hydrocarbons, drive: Drive::Methane };
        let mut told: BTreeMap<&str, Vec<i64>> = BTreeMap::new();
        let result = play_in(
            world,
            days,
            |world, view| bot.act(world, view),
            |event| {
                let News::Neighbour { what, .. } = &event.news else { return };
                let name = match what {
                    Gossip::Hello => return,
                    Gossip::Asks(request) => match request.aid {
                        world::Aid::Water => "просит воду",
                        world::Aid::Oxygen => "просит кислород",
                        world::Aid::Fuel => "просит горючее",
                    },
                    Gossip::Gave => "не дождался",
                    Gossip::BoughtHarvester => "купил комбайн",
                    Gossip::Robbed => "ограблен",
                    Gossip::FoughtOff => "отбился",
                    Gossip::Died { killed: true } => "УБИТ",
                    Gossip::Died { killed: false } => "ЗАДОХНУЛСЯ",
                    _ => "другое",
                };
                told.entry(name).or_default().push(event.time / DAY);
            },
        );
        println!("мир {seed}, соседей {neighbours}, игрок прожил {} сут: {told:?}", result.days);
    }
}
