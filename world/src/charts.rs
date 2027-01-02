//! Каталог астероидов: что старатель о них знает, и телескоп, который это знание обновляет.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::command::Refusal;
use crate::goods::Stock;
use crate::news::{Failure, News};
use crate::rocks::{Rock, RockId, RockKind, drifted};
use crate::ships::{Location, Place, ShipId};
use crate::units::{DAY, Point, Time};
use crate::world::{ProspectorId, World};

/// Запись в каталоге старателя.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chart {
    pub rock: RockId,
    /// Когда камень видели в последний раз и где.
    pub seen: Time,
    pub place: Point,
    /// Как быстро он, по мнению старателя, дрейфует, и насколько старатель может ошибаться, мм/с.
    pub drift: i64,
    pub drift_error: i64,
    pub kind: Option<RockKind>,
    /// Сколько там осталось. Известно только после визита.
    pub deposit: Option<Stock>,
}

impl Chart {
    /// Где камень должен быть сейчас.
    pub fn expected(&self, now: Time) -> Point {
        drifted(self.place, self.drift, now - self.seen)
    }

    /// Насколько далеко от этого места он может оказаться, м.
    pub fn radius(&self, now: Time) -> i64 {
        self.drift_error * (now - self.seen) / 1000
    }
}

/// На что можно посмотреть просто так.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Body {
    Ceres,
    Mercury,
    Venus,
    Earth,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
}

impl Body {
    /// Первой – соседка, остальные от Солнца.
    pub const ALL: [Body; 9] = [
        Body::Ceres,
        Body::Mercury,
        Body::Venus,
        Body::Earth,
        Body::Mars,
        Body::Jupiter,
        Body::Saturn,
        Body::Uranus,
        Body::Neptune,
    ];
}

/// Диапазоны телескопа и то, на что он смотрит.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    /// Видимый: где астероид.
    Visible(RockId),
    /// Спектрометр: из чего астероид. Заодно уточняет место.
    Spectrum(RockId),
    /// Тепловой: где корабль и живой ли он.
    Thermal(ShipId),
    /// Видимый, всё небо: нет ли незнакомых камней.
    Survey,
    /// Видимый: полюбоваться. Мир не знает, где планеты, для дела это не нужно.
    Body(Body),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watch {
    pub look: Look,
    pub left: Time,
}

/// Корабль прилетел туда, где камень должен быть, и ищет его.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Search {
    pub rock: RockId,
    pub until: Time,
    found: bool,
}

impl World {
    pub(crate) fn chart(&self, owner: ProspectorId, rock: RockId) -> Option<&Chart> {
        self.prospectors[owner.0 as usize].charts.iter().find(|chart| chart.rock == rock)
    }

    /// Каталог, с которым старатель приехал: место и дрейф известны примерно, состав – нет.
    pub(crate) fn hand_out_charts(&mut self, owner: ProspectorId) {
        for index in 0..self.rocks.len() {
            let seen = self.time - self.dice.between(FIRST_CHART_AGE.0, FIRST_CHART_AGE.1) * DAY;
            self.observe(owner, index, seen, CATALOGUE_DRIFT_ERROR);
        }
    }

    /// Записывает в каталог положение камня на момент `seen`.
    fn observe(&mut self, owner: ProspectorId, rock: usize, seen: Time, drift_error: i64) {
        let error = self.dice.between(-drift_error, drift_error);
        let rock = &self.rocks[rock];
        let old = self.chart(owner, rock.id);
        let chart = Chart {
            rock: rock.id,
            seen,
            place: rock.position(seen),
            drift: rock.drift_mm_s() + error,
            drift_error,
            kind: old.and_then(|chart| chart.kind),
            deposit: old.and_then(|chart| chart.deposit.clone()),
        };
        self.write_chart(owner, chart);
    }

    /// Запись о камне, когда корабль стоит у него: известно всё.
    fn exact_chart(&self, rock: &Rock) -> Chart {
        Chart {
            rock: rock.id,
            seen: self.time,
            place: rock.position(self.time),
            drift: rock.drift_mm_s(),
            drift_error: 0,
            kind: Some(rock.kind),
            deposit: Some(rock.deposit.clone()),
        }
    }

    /// Что старатель знает о камне сейчас. В каталог визит записывают раз в час, но пока у камня стоит корабль
    /// и он на связи, ждать записи незачем: всё видно и так.
    pub(crate) fn current_chart(&self, owner: ProspectorId, chart: &Chart) -> Chart {
        let place = Some(Place::Rock(chart.rock));
        let watched = (0..self.ships.len()).any(|index| {
            self.ships[index].owner == owner && self.ships[index].place() == place && self.in_touch(index)
        });
        match self.rock(chart.rock) {
            Some(rock) if watched => self.exact_chart(rock),
            _ => chart.clone(),
        }
    }

    /// Старатель узнаёт о камне всё, как будто побывал там.
    pub(crate) fn reveal(&mut self, owner: ProspectorId, rock: RockId) {
        if let Some(rock) = self.rock(rock) {
            let chart = self.exact_chart(rock);
            self.write_chart(owner, chart);
        }
    }

    fn write_chart(&mut self, owner: ProspectorId, chart: Chart) {
        let charts = &mut self.prospectors[owner.0 as usize].charts;
        match charts.iter_mut().find(|other| other.rock == chart.rock) {
            Some(old) => *old = chart,
            None => charts.push(chart),
        }
    }

    /// Обновляет запись о камне, у которого стоит корабль, если корабль на связи.
    pub(crate) fn note_rock(&mut self, index: usize) {
        if let Location::At(Place::Rock(id)) = self.ships[index].location
            && self.in_touch(index)
            && let Some(rock) = self.rock(id)
        {
            let chart = self.exact_chart(rock);
            self.write_chart(self.ships[index].owner, chart);
        }
    }

    // --- Поиск на месте ---

    /// Корабль долетел до места, где старатель рассчитывал застать камень.
    pub(crate) fn reach_rock(&mut self, index: usize, id: RockId, aimed: Point) {
        let miss = self.rock(id).map(|rock| rock.position(self.time).distance(aimed));
        if miss.is_some_and(|miss| miss <= SEEN_AT_ONCE) {
            return self.dock(index, id);
        }
        let findable = miss.filter(|miss| *miss <= SEARCH_LIMIT);
        let takes = findable.map_or(SEARCH_PATIENCE, |miss| miss * DAY / SEARCH_PER_DAY);
        let ship = &mut self.ships[index];
        ship.location = Location::At(Place::Void(aimed));
        ship.search = Some(Search { rock: id, until: self.time + takes, found: findable.is_some() });
        self.report(index, News::Searching { ship: self.ships[index].id, rock: id });
    }

    fn dock(&mut self, index: usize, id: RockId) {
        let place = Place::Rock(id);
        self.ships[index].location = Location::At(place);
        self.report(index, News::Arrived { ship: self.ships[index].id, place });
        self.note_rock(index);
    }

    /// Секунда поиска. Возвращает `true`, пока поиск не кончился.
    pub(crate) fn run_search(&mut self, index: usize) -> bool {
        let Some(search) = self.ships[index].search.clone() else { return false };
        if self.time < search.until {
            return true;
        }
        self.ships[index].search = None;
        if search.found && self.rock(search.rock).is_some() {
            self.dock(index, search.rock);
        } else {
            self.fail(index, Failure::RockNotFound);
        }
        false
    }

    // --- Телескоп ---

    pub(crate) fn point_telescope(&mut self, owner: ProspectorId, look: Look) -> Result<(), Refusal> {
        let home = self.module_index(owner);
        let left = match look {
            Look::Visible(rock) => {
                self.chart(owner, rock).ok_or(Refusal::UnknownRock)?;
                LOOK_VISIBLE
            }
            Look::Spectrum(rock) => {
                let chart = self.chart(owner, rock).ok_or(Refusal::UnknownRock)?;
                if chart.expected(self.time).distance(self.ship_position(home)) > SPECTRUM_RANGE {
                    return Err(Refusal::TooFar);
                }
                LOOK_SPECTRUM
            }
            Look::Thermal(ship) => {
                let index = self.ship_index(ship).filter(|index| self.ships[*index].owner == owner);
                index.ok_or(Refusal::UnknownShip)?;
                LOOK_THERMAL
            }
            Look::Survey => LOOK_SURVEY,
            Look::Body(_) => LOOK_BODY,
        };
        self.ships[home].base.as_mut().expect("у модуля есть хозяйство").telescope =
            Some(Watch { look, left });
        Ok(())
    }

    /// Секунда наблюдения.
    pub(crate) fn run_telescope(&mut self, home: usize) {
        let owner = self.ships[home].owner;
        let base = self.ships[home].base.as_mut().expect("у модуля есть хозяйство");
        let Some(watch) = &mut base.telescope else { return };
        watch.left -= 1;
        if watch.left > 0 {
            return;
        }
        let look = watch.look;
        base.telescope = None;
        let news = match look {
            Look::Body(body) => News::BodySeen { body },
            Look::Visible(id) | Look::Spectrum(id) => {
                match self.rocks.iter().position(|rock| rock.id == id) {
                    None => {
                        self.prospectors[owner.0 as usize].charts.retain(|chart| chart.rock != id);
                        News::RockGone { rock: id }
                    }
                    Some(index) => {
                        self.observe(owner, index, self.time, TELESCOPE_DRIFT_ERROR);
                        if let Look::Spectrum(_) = look {
                            let kind = self.rocks[index].kind;
                            let mut chart = self.chart(owner, id).expect("только что записали").clone();
                            chart.kind = Some(kind);
                            self.write_chart(owner, chart);
                            News::SpectrumTaken { rock: id, kind }
                        } else {
                            News::RockSeen { rock: id }
                        }
                    }
                }
            }
            Look::Thermal(id) => {
                let index = self.ship_index(id).expect("корабли не пропадают");
                let warm = self.ships[index].has_power();
                // Тёплую точку видно, а что с кораблём, по ней не понять: обновляется только место.
                let mut report = self.known(index);
                report.location = self.ships[index].location.clone();
                self.ships[index].report = Some(report);
                News::HeatSeen { ship: id, warm }
            }
            Look::Survey => {
                let here = self.ship_position(home);
                let unknown: Vec<usize> = (0..self.rocks.len())
                    .filter(|index| {
                        let rock = &self.rocks[*index];
                        self.chart(owner, rock.id).is_none()
                            && rock.position(self.time).distance(here) <= SURVEY_RANGE
                    })
                    .collect();
                for index in &unknown {
                    self.observe(owner, *index, self.time, TELESCOPE_DRIFT_ERROR);
                }
                self.notice_cold_rock(owner);
                News::Surveyed { found: unknown.len() as i64 }
            }
        };
        self.tell(owner, news);
    }
}
