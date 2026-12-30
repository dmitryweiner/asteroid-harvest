//! Все числа баланса. Физика проверена расчётом (см. план и тесты), менять её – только с новым расчётом.

use crate::goods::{Good, Node};
use crate::rocks::RockKind;
use crate::units::{DAY, Mass, Time};

// --- Место действия ---

/// Радиус области вокруг Цереры, м.
pub const REGION_RADIUS: i64 = 3_000_000_000;
/// Ближе к Церере астероидов нет, м: такие давно разобрали.
pub const CLEAR_OF_CERES: i64 = 100_000_000;
pub const ROCK_COUNT: usize = 50;
/// Доли видов, %.
pub const ROCK_KINDS: [(RockKind, i64); 5] = [
    (RockKind::DryCarbon, 50),
    (RockKind::RichCarbon, 20),
    (RockKind::Stony, 18),
    (RockKind::Metal, 8),
    (RockKind::Icy, 4),
];
/// Дрейф вдоль орбиты на каждый миллион километров ближе к Солнцу или дальше от него, м/с.
pub const DRIFT_M_S_PER_MILLION_KM: i64 = 65;

// Доступный буру запас, тонны (от и до). Это упрощение: до глубины комбайн не добирается, иначе в камне
// поперечником сто метров железа хватило бы на всю жизнь.
pub const RICH_WATER_TONS: (i64, i64) = (400, 1200);
pub const RICH_HYDROCARBON_TONS: (i64, i64) = (120, 360);
pub const METAL_IRON_TONS: (i64, i64) = (200, 600);
pub const IRON_PER_NICKEL: i64 = 10;
pub const ICY_WATER_TONS: (i64, i64) = (800, 3000);

// --- Начало игры ---

/// Расстояние от Цереры до дома, м (от и до).
pub const HOME_DISTANCE: (i64, i64) = (950_000_000, 1_050_000_000);
/// Расстояние от дома до ближайшего железо-никелевого астероида, м (от и до).
pub const FIRST_METAL_DISTANCE: (i64, i64) = (350_000_000, 650_000_000);

// --- Полёт ---

/// Крейсерская скорость, м/с.
pub const CRUISE_SPEED: i64 = 1000;
/// Разгон и торможение, мм/с².
pub const THRUST_MM_S2: i64 = 300;
/// Горючее на перелёт в тысячных от массы, с которой корабль прилетит. Формула Циолковского: разгон и торможение
/// дают 2 км/с, скорость истечения 3,7 км/с.
pub const BURN_PER_MILLE: i64 = 717;
/// Метан в горючем – одна часть из пяти по массе, остальное кислород.
pub const PROPELLANT_PARTS: i64 = 5;

// --- Корабли ---

pub const HARVESTER_DRY: Mass = Mass::tons(8);
pub const HARVESTER_HOLD: Mass = Mass::tons(20);
pub const HARVESTER_TANK: Mass = Mass::tons(50);
pub const MODULE_DRY: Mass = Mass::tons(20);
/// С таким остатком горючего новый комбайн прилетает к хозяину.
pub const NEW_HARVESTER_PROPELLANT: Mass = Mass::tons(10);

// Мощность, Вт. Солнце здесь даёт 177 Вт/м², панели превращают в ток четверть.
pub const HARVESTER_PANELS: i64 = 11_000; // 250 м²
pub const HARVESTER_IDLE: i64 = 2_000;
pub const DRILL_POWER: i64 = 6_000;
pub const MODULE_PANELS: i64 = 220_000; // 5000 м²
pub const MODULE_LIVING: i64 = 5_000;
// Батареи, Дж.
pub const KWH: i64 = 3_600_000;
pub const HARVESTER_BATTERY: i64 = 500 * KWH;
pub const MODULE_BATTERY: i64 = 1000 * KWH;

/// Сколько бур добывает за сутки.
pub const fn drill_per_day(good: Good) -> Mass {
    match good {
        Good::Iron => Mass::tons(4),
        Good::Nickel => Mass::kg(400),
        Good::Hydrocarbons => Mass::kg(1500),
        Good::Water => Mass::tons(4),
        Good::Methane | Good::Oxygen => Mass::ZERO,
    }
}

// --- Церера ---

/// Цены в сотых долях кредита за килограмм. `buy` – почём Церера продаёт старателю, если продаёт вообще.
pub struct Price {
    pub sell: i64,
    pub buy: Option<i64>,
}

pub const fn price(good: Good) -> Price {
    match good {
        Good::Nickel => Price { sell: 1200, buy: None },
        Good::Methane => Price { sell: 500, buy: Some(700) },
        Good::Hydrocarbons => Price { sell: 350, buy: None },
        Good::Iron => Price { sell: 250, buy: None },
        Good::Oxygen => Price { sell: 10, buy: Some(30) },
        Good::Water => Price { sell: 5, buy: None },
    }
}

pub const PART_PRICE: i64 = 6_000;
pub const HARVESTER_PRICE: i64 = 150_000;
/// Столько нужно накопить на пенсию.
pub const PENSION: i64 = 2_000_000;
pub const PART_MASS: Mass = Mass::kg(50);

// --- Что есть у старателя в начале ---

pub const FIRST_MONEY: i64 = 15_000;
/// Горючее на складе модуля: метан и кислород к нему. На несколько рейсов комбайна.
pub const FIRST_PROPELLANT: Mass = Mass::tons(40);
/// Кислород для дыхания сверх горючего, суток.
pub const FIRST_BREATH_DAYS: i64 = 60;
/// Старатель вдыхает за сутки.
pub const BREATH_PER_DAY: Mass = Mass::grams(840);

// --- Модуль ---

/// Энергия на переработку килограмма воды: электролиз с потерями.
pub const JOULES_PER_KG_WATER: i64 = 5 * KWH;
/// Пока батарея модуля не полна, на её зарядку уходит столько, Вт.
pub const MODULE_CHARGING: i64 = 20_000;
pub const PRINTER_POWER: i64 = 3_000;
pub const PRINT_TIME: Time = 4 * DAY;
/// Сырьё на одну запчасть.
pub const PRINT_COST: [(Good, Mass); 3] =
    [(Good::Iron, Mass::kg(35)), (Good::Nickel, Mass::kg(5)), (Good::Hydrocarbons, Mass::kg(10))];
/// На столько запчастей хватит сырья в начале игры.
pub const FIRST_PRINTS: i64 = 2;
/// Когда предупреждать о кислороде: осталось меньше стольких суток.
pub const OXYGEN_ALARMS: [i64; 4] = [30, 10, 3, 1];

// --- Износ ---

/// Вероятность дожить до времени `t` без поломки – `exp(-(t/T)²)`: новый узел ломается редко, старый часто.
/// Здесь `T`, сутки работы. Панели и передатчик работают всегда, двигатель – пока корабль летит.
pub const fn node_life(node: Node) -> i64 {
    match node {
        Node::Panels => 400,
        Node::Engine => 200,
        Node::Drill => 100,
        Node::Processor => 250,
        Node::Transmitter => 400,
    }
}
