//! Одна партия: мир, журнал и скорость времени.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use world::{Command, News, ProspectorId, Refusal, View, World};

use crate::journal::{Journal, Tone, small_talk};

/// Старатель пока один.
pub const ME: ProspectorId = ProspectorId(0);

/// Во сколько раз время мира быстрее настоящего.
pub const SPEEDS: [i64; 5] = [1, 10, 60, 600, 3600];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Game {
    pub world: World,
    pub journal: Journal,
    /// Номер скорости в `SPEEDS`.
    pub speed: usize,
    #[serde(skip)]
    pub paused: bool,
    /// Доли секунды мира, которые ещё не прожиты, мкс.
    #[serde(skip)]
    debt: i64,
    /// Что случилось с тех пор, как пульт спрашивал в последний раз.
    #[serde(skip)]
    fresh: Fresh,
}

/// Случившееся: по нему пульт пищит и показывает снимки.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    News(News),
    /// Чья-то болтовня: от кого и что.
    Chatter(&'static str, &'static str),
}

/// Очередь для пульта – не часть партии, поэтому при сравнении партий её не видно.
#[derive(Clone, Debug, Default)]
struct Fresh(Vec<Heard>);

impl PartialEq for Fresh {
    fn eq(&self, _: &Fresh) -> bool {
        true
    }
}

impl Game {
    pub fn new(seed: u64) -> Game {
        let mut journal = Journal::default();
        journal.greet();
        let mut world = World::new(seed);
        world.enliven();
        Game { world, journal, speed: 0, paused: false, debt: 0, fresh: Fresh::default() }
    }

    /// Забирает всё, что случилось с прошлого раза.
    pub fn take_heard(&mut self) -> Vec<Heard> {
        std::mem::take(&mut self.fresh.0)
    }

    pub fn view(&self) -> View {
        self.world.view(ME)
    }

    /// Прошло `real` настоящего времени. Возвращает `false`, если старатель погиб.
    pub fn advance(&mut self, real: Duration) -> bool {
        if self.paused {
            return self.view().alive;
        }
        self.debt += real.as_micros() as i64 * SPEEDS[self.speed];
        let ticks = self.debt / 1_000_000;
        self.debt %= 1_000_000;
        for _ in 0..ticks {
            if !self.tick() {
                return false;
            }
        }
        true
    }

    fn tick(&mut self) -> bool {
        self.world.tick();
        if let Some((source, text)) = small_talk(self.world.time()) {
            self.journal.write(self.world.time(), source, text, Tone::Calm);
            self.fresh.0.push(Heard::Chatter(source, text));
        }
        !self.take_news()
    }

    /// Переписывает новости в журнал. Возвращает `true`, если последняя из них – последняя вообще.
    fn take_news(&mut self) -> bool {
        let mut events = self.world.take_events();
        events.retain(|event| event.owner == ME);
        if events.is_empty() {
            return false;
        }
        let view = self.view();
        for event in &events {
            self.journal.news(&view, event.time, &event.news);
            self.fresh.0.push(Heard::News(event.news.clone()));
        }
        events.iter().any(|event| matches!(event.news, News::Suffocated | News::Killed))
    }

    pub fn execute(&mut self, command: Command) -> Result<(), Refusal> {
        let result = self.world.execute(ME, command);
        self.take_news();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::{DAY, HOUR};

    #[test]
    fn speed_multiplies_time_without_losing_fractions() {
        for (speed, factor) in SPEEDS.iter().enumerate() {
            let mut game = Game::new(1);
            game.speed = speed;
            for _ in 0..40 {
                game.advance(Duration::from_millis(50));
            }
            assert_eq!(game.world.time(), 2 * factor);
        }
    }

    #[test]
    fn pause_stops_time() {
        let mut game = Game::new(1);
        game.paused = true;
        assert!(game.advance(Duration::from_secs(5)));
        assert_eq!(game.world.time(), 0);
    }

    #[test]
    fn something_is_written_every_day_even_if_nothing_happens() {
        let mut game = Game::new(1);
        game.speed = 4;
        let before = game.journal.entries().len();
        game.advance(Duration::from_secs((10 * DAY / 3600) as u64));
        assert!((9..=30).contains(&(game.journal.entries().len() - before)));
    }

    #[test]
    fn breath_runs_out_and_the_game_ends() {
        let mut game = Game::new(1);
        game.speed = 4;
        // Продаём всё, чем дышим, – нет, так нельзя: просто выпускаем кислород в комбайн.
        let ship = game.view().ships[1].id;
        let brim = Command::Refuel { ship, mass: world::Mass::tons(50) };
        game.execute(brim).unwrap();
        assert!(game.advance(Duration::from_secs((50 * DAY / 3600) as u64)), "ещё дышит");
        assert!(!game.advance(Duration::from_secs((15 * DAY / 3600) as u64)));
        assert!(game.world.time() < 61 * DAY + HOUR);
    }
}
