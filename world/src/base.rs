//! Хозяйство модуля: дыхание, переработчик и принтер.

use serde::{Deserialize, Serialize};

use crate::balance::*;
use crate::charts::Watch;
use crate::command::Refusal;
use crate::flight::Drive;
use crate::goods::{Good, Node, Stock};
use crate::news::News;
use crate::pirates::Guard;
use crate::units::{Mass, Time};
use crate::world::{ProspectorId, World};

/// Что делает переработчик.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Processor {
    #[default]
    Off,
    /// Из 9 кг воды 8 кг кислорода.
    Oxygen,
    /// Из 72 кг воды и 12 кг углеводородов 16 кг метана и 64 кг кислорода. Лишний водород улетает в космос.
    Fuel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Printing {
    pub node: Node,
    /// Сколько ещё печатать.
    pub left: Time,
}

/// То, что есть только у модуля.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Base {
    pub processor: Processor,
    pub printing: Option<Printing>,
    pub telescope: Option<Watch>,
    /// Переработчик включён, но сырьё кончилось, и об этом уже сказано.
    pub starved: bool,
    /// О каком остатке кислорода уже предупредили, сутки.
    pub(crate) oxygen_alarm: i64,
    /// Что противометеоритная система делает сама.
    #[serde(default)]
    pub guard: Guard,
    /// Болванки для рельсотрона.
    #[serde(default = "first_slugs")]
    pub slugs: i64,
    /// Сколько ещё отливать болванки, если принтер занят ими.
    #[serde(default)]
    pub casting: Option<Time>,
}

fn first_slugs() -> i64 {
    FIRST_SLUGS
}

impl Default for Base {
    fn default() -> Base {
        Base {
            processor: Processor::Off,
            printing: None,
            telescope: None,
            starved: false,
            oxygen_alarm: i64::MAX,
            guard: Guard::default(),
            slugs: FIRST_SLUGS,
            casting: None,
        }
    }
}

/// На сколько суток дыхания хватит кислорода.
pub fn breath_days(oxygen: Mass) -> i64 {
    oxygen.times(BREATH_PER_DAY)
}

/// Сколько горючего выйдет из сырья на складе.
pub fn fuel_from_raw(stock: &Stock) -> Mass {
    let water = stock[Good::Water].min(stock[Good::Hydrocarbons].part(72, 12));
    water.part(80, 72)
}

/// Каким станет склад, когда переработчик сделает горючее из всего сырья.
pub fn after_processing(stock: &Stock) -> Stock {
    let mut stock = stock.clone();
    let enough = (stock[Good::Water].whole_kg() + 1) * JOULES_PER_KG_WATER;
    process(&mut stock, Processor::Fuel, enough);
    stock
}

/// Сколько сырья нужно, чтобы сделать столько горючего: вода и углеводороды.
pub fn raw_for_fuel(fuel: Mass) -> (Mass, Mass) {
    (fuel.part(72, 80), fuel.part(12, 80))
}

/// Сколько горючего переработчик делает за сутки, если сырья вдоволь, а батарея полна.
pub fn fuel_per_day(drive: Drive) -> Mass {
    let reactor = if drive == Drive::Fusion { REACTOR_POWER } else { 0 };
    let joules = (MODULE_PANELS + reactor - MODULE_LIVING) * crate::units::DAY;
    Mass::kg(joules / JOULES_PER_KG_WATER).part(80, 72)
}

/// Перерабатывает сырьё на энергию не больше `joules`. Возвращает, сколько энергии ушло.
fn process(stock: &mut Stock, mode: Processor, joules: i64) -> i64 {
    let kg = Mass::kg(1).as_micrograms() as i128;
    let mut water = Mass::micrograms((joules as i128 * kg / JOULES_PER_KG_WATER as i128) as i64);
    water = water.min(stock[Good::Water]);
    match mode {
        Processor::Off => return 0,
        Processor::Oxygen => {
            stock[Good::Oxygen] += water.part(8, 9);
        }
        Processor::Fuel => {
            water = water.min(stock[Good::Hydrocarbons].part(72, 12));
            stock.take(Good::Hydrocarbons, water.part(12, 72));
            stock[Good::Methane] += water.part(16, 72);
            stock[Good::Oxygen] += water.part(64, 72);
        }
    }
    stock.take(Good::Water, water);
    (water.as_micrograms() as i128 * JOULES_PER_KG_WATER as i128 / kg) as i64
}

impl World {
    /// Отдаёт переработчику свободную мощность. Возвращает, сколько он взял.
    pub(crate) fn run_processor(&mut self, index: usize, joules: i64) -> i64 {
        let ship = &mut self.ships[index];
        let works = ship.works(Node::Processor);
        let Some(base) = &mut ship.base else { return 0 };
        if base.processor == Processor::Off || !works || joules <= 0 {
            return 0;
        }
        let used = process(&mut ship.hold, base.processor, joules);
        let starved = used == 0;
        let news = starved && !base.starved;
        base.starved = starved;
        if used > 0 {
            ship.wear_out(Node::Processor);
        }
        if news {
            self.tell(self.ships[index].owner, News::ProcessorStarved);
        }
        used
    }

    pub(crate) fn run_printer(&mut self, index: usize) {
        let ship = &mut self.ships[index];
        let owner = ship.owner;
        let Some(printing) = ship.base.as_mut().and_then(|base| base.printing.as_mut()) else { return };
        printing.left -= 1;
        if printing.left <= 0 {
            let node = printing.node;
            ship.base.as_mut().expect("принтер есть").printing = None;
            ship.parts.add(node);
            self.tell(owner, News::Printed { node });
        }
    }

    pub(crate) fn print(&mut self, owner: ProspectorId, node: Node) -> Result<(), Refusal> {
        let home = self.module_index(owner);
        let ship = &mut self.ships[home];
        let base = ship.base.as_mut().expect("у модуля есть хозяйство");
        if base.printing.is_some() || base.casting.is_some() {
            return Err(Refusal::Busy);
        }
        if PRINT_COST.iter().any(|(good, mass)| ship.hold[*good] < *mass) {
            return Err(Refusal::NoMaterials);
        }
        for (good, mass) in PRINT_COST {
            ship.hold.take(good, mass);
        }
        base.printing = Some(Printing { node, left: PRINT_TIME });
        Ok(())
    }

    pub(crate) fn set_processor(&mut self, owner: ProspectorId, mode: Processor) {
        let home = self.module_index(owner);
        let base = self.ships[home].base.as_mut().expect("у модуля есть хозяйство");
        base.processor = mode;
        base.starved = false;
    }

    /// Одна секунда дыхания.
    pub(crate) fn breathe(&mut self, who: usize) {
        if !self.prospectors[who].alive {
            return;
        }
        let owner = self.prospectors[who].id;
        let home = self.module_index(owner);
        let breath = BREATH_PER_DAY.per_second_of_day();
        if self.ships[home].hold.take(Good::Oxygen, breath) < breath {
            self.prospectors[who].alive = false;
            self.tell(owner, News::Suffocated);
        }
    }

    /// Предупреждает об остатке кислорода, о каждом рубеже один раз.
    pub(crate) fn check_oxygen(&mut self, who: usize) {
        if !self.prospectors[who].alive {
            return;
        }
        let owner = self.prospectors[who].id;
        let home = self.module_index(owner);
        let days = breath_days(self.ships[home].hold[Good::Oxygen]);
        let level = OXYGEN_ALARMS.into_iter().filter(|level| days < *level).min().unwrap_or(i64::MAX);
        let base = self.ships[home].base.as_mut().expect("у модуля есть хозяйство");
        let worse = level < base.oxygen_alarm;
        base.oxygen_alarm = level;
        if worse {
            self.tell(owner, News::OxygenLow { days });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::DAY;

    #[test]
    fn chemistry_keeps_mass_except_for_spare_hydrogen() {
        let mut stock = Stock::default();
        stock[Good::Water] = Mass::kg(72);
        stock[Good::Hydrocarbons] = Mass::kg(12);
        process(&mut stock, Processor::Fuel, 1000 * JOULES_PER_KG_WATER);
        assert_eq!(stock[Good::Methane], Mass::kg(16));
        assert_eq!(stock[Good::Oxygen], Mass::kg(64));
        assert!(stock[Good::Water].is_zero() && stock[Good::Hydrocarbons].is_zero());

        stock[Good::Water] = Mass::kg(9);
        process(&mut stock, Processor::Oxygen, 1000 * JOULES_PER_KG_WATER);
        assert_eq!(stock[Good::Oxygen], Mass::kg(64 + 8));
    }

    #[test]
    fn panels_process_about_a_ton_of_water_a_day() {
        let mut stock = Stock::default();
        stock[Good::Water] = Mass::tons(5);
        for _ in 0..DAY {
            process(&mut stock, Processor::Oxygen, MODULE_PANELS - MODULE_LIVING);
        }
        let used = Mass::tons(5) - stock[Good::Water];
        assert!((1000..1100).contains(&used.whole_kg()), "{used:?}");
    }

    #[test]
    fn fuel_forecast_matches_the_processor() {
        let mut stock = Stock::default();
        stock[Good::Water] = Mass::tons(6);
        stock[Good::Hydrocarbons] = Mass::tons(30);
        let promised = fuel_from_raw(&stock);
        let (water, hydrocarbons) = raw_for_fuel(promised);
        assert_eq!((water.whole_kg(), hydrocarbons.whole_kg()), (5999, 999));
        for _ in 0..DAY {
            process(&mut stock, Processor::Fuel, MODULE_PANELS - MODULE_LIVING);
        }
        let made = crate::orders::propellant_in(&stock);
        assert!((made - fuel_per_day(Drive::Methane)).whole_kg().abs() <= 2, "{made:?}");
        for _ in 0..6 * DAY {
            process(&mut stock, Processor::Fuel, MODULE_PANELS - MODULE_LIVING);
        }
        let made = crate::orders::propellant_in(&stock);
        assert!((made - promised).whole_kg().abs() <= 2, "{made:?} {promised:?}");
    }

    #[test]
    fn processor_never_takes_more_energy_than_given() {
        let mut stock = Stock::default();
        stock[Good::Water] = Mass::kg(100);
        assert!(process(&mut stock, Processor::Oxygen, 1000) <= 1000);
        assert_eq!(process(&mut Stock::default(), Processor::Oxygen, 1000), 0);
    }
}
