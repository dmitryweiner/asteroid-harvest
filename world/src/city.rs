//! Жизнь Цереры: кто родился, сколько сдали металла, что построили и на что подняли цену.
//!
//! Рождения случайны, добыча чужих старателей – оценка, а то, что сдали жители этого мира, посчитано точно.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::dice::{BILLION, Dice};
use crate::goods::{Good, Stock};
use crate::news::News;
use crate::units::{DAY, HOUR, Mass, Time};
use crate::world::World;

/// Временно дорогой товар.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Promo {
    pub good: Good,
    /// На столько процентов дороже обычного.
    pub percent: i64,
    pub until: Time,
}

/// Добрая новость с Цереры.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CityNews {
    Born {
        count: i64,
        population: i64,
    },
    /// Сколько старатели сдали за месяц, и сколько из этого ваше.
    Delivered {
        all: Stock,
        yours: Stock,
    },
    /// Из сданного железа построили что-то полезное. Номер постройки по порядку.
    Built {
        number: i64,
    },
    Promo(Promo),
    PromoOver {
        good: Good,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct City {
    dice: Dice,
    population: i64,
    born: i64,
    /// Когда о них говорили в последний раз.
    congratulated: Time,
    /// Сдано с последнего отчёта.
    delivered: Stock,
    /// Когда был этот отчёт.
    reported: Time,
    /// Железо, которое ещё не пошло в дело.
    iron: Mass,
    built: i64,
    pub(crate) promo: Option<Promo>,
    next_promo: Time,
}

/// Цена килограмма в сотых долях кредита с учётом акции. Выше той, по которой Церера продаёт сама, не бывает:
/// иначе товар перепродавали бы у причала.
pub(crate) fn sell_cents(promo: Option<Promo>, good: Good) -> i64 {
    let Price { sell, buy } = price(good);
    let raised =
        promo.filter(|promo| promo.good == good).map_or(sell, |promo| sell * (100 + promo.percent) / 100);
    buy.map_or(raised, |buy| raised.min(buy * 95 / 100)).max(sell)
}

impl City {
    pub(crate) fn new(now: Time, mut dice: Dice) -> City {
        let population = dice.between(CITY_POPULATION.0, CITY_POPULATION.1);
        // С какой постройки начать: в каждом мире своя очередь.
        let built = dice.between(0, 99);
        let next_promo = now + dice.between(FIRST_PROMO.0, FIRST_PROMO.1);
        City {
            dice,
            population,
            born: 0,
            congratulated: now,
            delivered: Stock::default(),
            reported: now,
            iron: Mass::ZERO,
            built,
            promo: None,
            next_promo,
        }
    }

    /// Час жизни города. Возвращает новости, если они есть.
    fn live(&mut self, now: Time) -> Vec<CityNews> {
        let mut news = Vec::new();
        let chance =
            BILLION as i128 * self.population as i128 * BIRTHS_PER_THOUSAND as i128 / (1000 * 365 * 24);
        if self.dice.happens(chance as i64) {
            self.born += 1;
            self.population += 1;
        }
        if now % DAY == 0 {
            let iron = Mass::tons(self.dice.between(OTHERS_IRON_TONS.0, OTHERS_IRON_TONS.1));
            self.accept(Good::Iron, iron);
            self.accept(Good::Nickel, iron.part(1, IRON_PER_NICKEL));
        }
        // Новости выходят в разные часы, чтобы не шли подряд.
        if now - self.congratulated >= 7 * DAY && now % DAY == 10 * HOUR && self.born > 0 {
            self.congratulated = now;
            let count = std::mem::take(&mut self.born);
            news.push(CityNews::Born { count, population: self.population });
        }
        if self.iron >= BUILDING_IRON && now % DAY == 15 * HOUR {
            self.iron -= BUILDING_IRON;
            self.built += 1;
            news.push(CityNews::Built { number: self.built - 1 });
        }
        match self.promo {
            Some(promo) if now >= promo.until => {
                self.promo = None;
                self.next_promo = now + self.dice.between(PROMO_GAP.0, PROMO_GAP.1);
                news.push(CityNews::PromoOver { good: promo.good });
            }
            None if now >= self.next_promo => {
                let good = PROMO_GOODS[self.dice.between(0, PROMO_GOODS.len() as i64 - 1) as usize];
                let percent = 5 * self.dice.between(PROMO_PERCENT.0 / 5, PROMO_PERCENT.1 / 5);
                let until = now + DAY * self.dice.between(PROMO_DAYS.0, PROMO_DAYS.1);
                let mut promo = Promo { good, percent, until };
                // Объявляют то, что заплатят на самом деле.
                promo.percent = sell_cents(Some(promo), good) * 100 / price(good).sell - 100;
                self.promo = Some(promo);
                news.push(CityNews::Promo(promo));
            }
            _ => {}
        }
        news
    }

    pub(crate) fn accept(&mut self, good: Good, mass: Mass) {
        self.delivered[good] += mass;
        if good == Good::Iron {
            self.iron += mass;
        }
    }
}

impl World {
    pub(crate) fn promo(&self) -> Option<Promo> {
        self.city.as_ref().and_then(|city| city.promo)
    }

    /// Час жизни Цереры. Новости слышат все, у кого есть связь.
    pub(crate) fn run_city(&mut self) {
        let now = self.time;
        let Some(city) = &mut self.city else { return };
        let news = city.live(now);
        let month = now - city.reported >= 30 * DAY && now % DAY == 12 * HOUR;
        let report = month.then(|| {
            city.reported = now;
            std::mem::take(&mut city.delivered)
        });
        for who in 0..self.prospectors.len() {
            let owner = self.prospectors[who].id;
            if !self.prospectors[who].alive {
                continue;
            }
            for one in &news {
                self.tell_by_radio(owner, News::City(one.clone()));
            }
            if let Some(all) = &report {
                let yours = std::mem::take(&mut self.prospectors[who].delivered);
                self.tell_by_radio(owner, News::City(CityNews::Delivered { all: all.clone(), yours }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn year() -> Vec<(Time, CityNews)> {
        let mut city = City::new(0, Dice::new(5));
        (1..=365 * 24)
            .flat_map(|hour| city.live(hour * HOUR).into_iter().map(move |news| (hour * HOUR, news)))
            .collect()
    }

    #[test]
    fn births_match_the_population() {
        let born: i64 = year()
            .iter()
            .map(|(_, news)| if let CityNews::Born { count, .. } = news { *count } else { 0 })
            .sum();
        let expected = CITY_POPULATION.0 * BIRTHS_PER_THOUSAND / 1000;
        assert!((expected * 8 / 10..expected * 15 / 10).contains(&born), "{born} {expected}");
    }

    #[test]
    fn promos_come_and_go_and_last_long_enough_to_fly() {
        let (mut began, mut count) = (None, 0);
        for (time, news) in year() {
            match news {
                CityNews::Promo(promo) => {
                    assert!(began.is_none() && promo.percent >= 15, "{promo:?}");
                    began = Some(time);
                    count += 1;
                }
                CityNews::PromoOver { .. } => {
                    assert!(time - began.take().unwrap() >= PROMO_DAYS.0 * DAY);
                }
                _ => {}
            }
        }
        assert!((2..=6).contains(&count), "{count}");
    }

    #[test]
    fn nothing_can_be_resold_at_the_dock() {
        for good in Good::ALL {
            let promo = Promo { good, percent: 500, until: 0 };
            if let Some(buy) = price(good).buy {
                assert!(sell_cents(Some(promo), good) < buy, "{good:?}");
            }
            assert_eq!(sell_cents(None, good), price(good).sell);
        }
    }

    #[test]
    fn something_is_built_every_few_weeks() {
        let built = year().iter().filter(|(_, news)| matches!(news, CityNews::Built { .. })).count();
        assert!((12..30).contains(&built), "{built}");
    }
}
