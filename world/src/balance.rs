//! Все числа баланса. Физика проверена расчётом (см. план и тесты), менять её – только с новым расчётом.

use crate::flight::Drive;
use crate::goods::{Good, Node};
use crate::rocks::RockKind;
use crate::ships::{ShipKind, Upgrade};
use crate::units::{DAY, HOUR, MINUTE, Mass, Time};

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
/// Обычный дальний перелёт, от дома до Цереры, м.
pub const USUAL_FLIGHT: i64 = 1_000_000_000;
/// Метан в горючем – одна часть из пяти по массе, остальное кислород.
pub const PROPELLANT_PARTS: i64 = 5;

/// Двигатель, который выбрасывает воду.
pub struct Thruster {
    /// Тяга, мН.
    pub force: i64,
    /// Расход воды, мкг/с: тяга, делённая на скорость истечения.
    pub flow: i64,
    /// Крейсерская скорость, м/с. Ионный до неё не разгоняется никогда.
    pub cruise: i64,
}

/// Тяга при мощности `P`, КПД 65% и скорости истечения 30 км/с – `2·0,65·P/30 000`. У комбайна 110 кВт,
/// у модуля 220 кВт. У термоядерного в струе 30 МВт, скорость истечения 50 км/с. Такой КПД на воде
/// и 10 кВт на килограмм реактора – это техника будущего. `None` – двигатель на метане.
pub const fn thruster(drive: Drive, kind: ShipKind) -> Option<Thruster> {
    match (drive, kind) {
        (Drive::Methane, _) => None,
        (Drive::Ion, ShipKind::Harvester) => Some(Thruster { force: 4_767, flow: 158_900, cruise: 5000 }),
        (Drive::Ion, ShipKind::Module) => Some(Thruster { force: 9_533, flow: 317_800, cruise: 5000 }),
        (Drive::Fusion, _) => Some(Thruster { force: 1_200_000, flow: 24_000_000, cruise: 5000 }),
    }
}

// --- Корабли ---

pub const HARVESTER_DRY: Mass = Mass::tons(8);
pub const HARVESTER_HOLD: Mass = Mass::tons(20);
pub const HARVESTER_TANK: Mass = Mass::tons(50);
pub const MODULE_DRY: Mass = Mass::tons(20);
/// Насколько двигатель тяжелее метанового: преобразователи и панели или реактор с радиаторами.
pub const fn engine_mass(drive: Drive) -> Mass {
    match drive {
        Drive::Methane => Mass::ZERO,
        Drive::Ion => Mass::tons(2),
        Drive::Fusion => Mass::tons(3),
    }
}

/// Скорость истечения, м/с. Из неё и из тяги получается расход в `thruster`.
pub const fn exhaust(drive: Drive) -> i64 {
    match drive {
        Drive::Methane => 3_700,
        Drive::Ion => 30_000,
        Drive::Fusion => 50_000,
    }
}

/// Крейсерская скорость, м/с. Ионный до неё не разгоняется никогда.
pub const fn cruise_speed(drive: Drive) -> i64 {
    match drive {
        Drive::Methane => CRUISE_SPEED,
        Drive::Ion | Drive::Fusion => 5_000,
    }
}

/// Дополнительный трюм и дополнительные баки: сколько входит, сколько весят сами и почём.
pub const EXTRA_HOLD: Mass = Mass::tons(10);
pub const EXTRA_HOLD_MASS: Mass = Mass::tons(1);
pub const EXTRA_TANK: Mass = Mass::tons(25);
pub const EXTRA_TANK_MASS: Mass = Mass::kg(1250);
pub const fn upgrade_price(what: Upgrade) -> i64 {
    match what {
        Upgrade::Hold => 40_000,
        Upgrade::Tank => 25_000,
    }
}

/// Возвращаться медленнее, чем на такой доле обычной скорости, корабль не станет: одна `n`-я.
pub const SLOWEST_RETURN: i64 = 4;
/// Сколько суток дыхания модуль не тратит на возврат.
pub const RETURN_BREATH_DAYS: i64 = 30;

/// Запас воды сверх расчёта, %: за месяцы пути и дом, и цель успевают уйти дальше, чем ждали.
pub const WATER_RESERVE: i64 = 10;

/// С таким остатком горючего новый комбайн прилетает к хозяину.
pub const NEW_HARVESTER_PROPELLANT: Mass = Mass::tons(10);

/// То же для комбайна с ионным двигателем, вода.
pub const NEW_HARVESTER_WATER: Mass = Mass::tons(2);

// Мощность, Вт. Солнце здесь даёт 177 Вт/м², панели превращают в ток четверть.
pub const HARVESTER_PANELS: i64 = 11_000; // 250 м²
/// Панели ионного двигателя комбайна: ещё 2500 м². В полёте всё уходит в тягу.
pub const ION_PANELS: i64 = 110_000;
/// Сколько тока даёт термоядерный реактор на стоянке, если двигатель исправен.
pub const REACTOR_POWER: i64 = 200_000;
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
        Good::Nickel => Price { sell: 1000, buy: None },
        Good::Methane => Price { sell: 500, buy: Some(700) },
        Good::Hydrocarbons => Price { sell: 350, buy: None },
        // Железо продают, чтобы было из чего отлить болванки, если своего рядом нет.
        Good::Iron => Price { sell: 250, buy: Some(400) },
        Good::Oxygen => Price { sell: 10, buy: Some(30) },
        // Воду продают ради ионных и термоядерных двигателей.
        Good::Water => Price { sell: 5, buy: Some(20) },
    }
}

// Город. Родившихся считает случай, добычу чужих старателей – тоже, в среднем по полтонны железа в сутки на каждого
// из трёхсот.
pub const CITY_POPULATION: (i64, i64) = (38_000, 44_000);
/// Рождений в год на тысячу жителей, как на Земле в 2020-х.
pub const BIRTHS_PER_THOUSAND: i64 = 16;
pub const OTHERS_IRON_TONS: (i64, i64) = (100, 200);
/// Столько железа уходит на одну постройку.
pub const BUILDING_IRON: Mass = Mass::tons(3000);

/// На что бывают акции. Кислород и воду город не ищет: у него свой лёд.
pub const PROMO_GOODS: [Good; 4] = [Good::Iron, Good::Nickel, Good::Hydrocarbons, Good::Methane];
pub const PROMO_PERCENT: (i64, i64) = (20, 60);
/// Сколько суток длится акция: за это время надо успеть слетать.
pub const PROMO_DAYS: (i64, i64) = (30, 60);
pub const PROMO_GAP: (Time, Time) = (40 * DAY, 90 * DAY);
pub const FIRST_PROMO: (Time, Time) = (15 * DAY, 40 * DAY);

pub const PART_PRICE: i64 = 6_000;
pub const HARVESTER_PRICE: i64 = 150_000;
/// Двигатель вместе с установкой.
pub const fn engine_price(drive: Drive) -> i64 {
    match drive {
        Drive::Methane => 10_000,
        Drive::Ion => 60_000,
        Drive::Fusion => PENSION,
    }
}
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
/// Ионный двигатель летит впятеро дольше, но и служит дольше: такие на испытаниях работали больше 50 000 часов.
pub const fn node_life(node: Node, drive: Drive) -> i64 {
    match node {
        Node::Engine if matches!(drive, Drive::Ion) => 1000,
        Node::Panels => 400,
        Node::Engine => 200,
        Node::Drill => 100,
        Node::Processor => 250,
        Node::Transmitter => 400,
    }
}

// --- Знание о мире ---

/// Возраст записей в каталоге, с которым старатель начинает, сутки (от и до).
pub const FIRST_CHART_AGE: (i64, i64) = (10, 200);
/// Погрешность дрейфа, мм/с: в старом каталоге, после наблюдения в телескоп и после визита.
pub const CATALOGUE_DRIFT_ERROR: i64 = 10_000;
pub const TELESCOPE_DRIFT_ERROR: i64 = 3_000;
/// Ближе этого корабль видит астероид сразу, м.
pub const SEEN_AT_ONCE: i64 = 2_000_000;
/// Такую ошибку в положении поиск снимает за сутки, м. Поправку к курсу считаем бесплатной: это упрощение.
pub const SEARCH_PER_DAY: i64 = 20_000_000;
/// Дальше этого камень с борта уже не найти, м.
pub const SEARCH_LIMIT: i64 = 60_000_000;
/// Столько корабль ищет, прежде чем сдаться.
pub const SEARCH_PATIENCE: Time = 3 * DAY;

pub const TELESCOPE_POWER: i64 = 1_000;
pub const LOOK_VISIBLE: Time = 2 * HOUR;
pub const LOOK_SPECTRUM: Time = 8 * HOUR;
pub const LOOK_THERMAL: Time = 6 * HOUR;
pub const LOOK_SURVEY: Time = 2 * DAY;
pub const LOOK_BODY: Time = HOUR;
/// Дальше этого спектр стометрового камня уже не разобрать, м.
pub const SPECTRUM_RANGE: i64 = 1_500_000_000;
/// На таком расстоянии обзор неба замечает незнакомый камень, м.
pub const SURVEY_RANGE: i64 = 2_000_000_000;

// --- Сигнал бедствия ---

/// Через столько прилетает сосед.
pub const SOS_WAIT: Time = 7 * DAY;
pub const SOS_COST: i64 = 20_000;
/// Кислород, который он привозит, в сутках дыхания.
pub const SOS_BREATH_DAYS: i64 = 60;
/// Горючее для комбайна, который застрял вместе с модулем у камня без воды: хватит слетать на Цереру с грузом 5 т.
pub const SOS_HOME_PROPELLANT: Mass = Mass::tons(10);
/// То же водой для ионного или термоядерного.
pub const SOS_HOME_WATER: Mass = Mass::tons(4);
/// Какую часть выручки Церера удерживает в счёт долга: одну `n`-ю.
pub const DEBT_SHARE: i64 = 2;

// --- Соседи ---

/// Сколько их (от и до).
pub const NEIGHBOURS: (i64, i64) = (2, 3);
/// На каком расстоянии вдоль орбиты селятся и насколько далеко от неё, м. Неделя пути.
pub const NEIGHBOUR_DISTANCE: (i64, i64) = (350_000_000, 600_000_000);
pub const NEIGHBOUR_ASIDE: i64 = 80_000_000;
/// Чем торгует каждый из них, по порядку характеров.
pub const NEIGHBOUR_GOALS: [Good; 4] = [Good::Hydrocarbons, Good::Nickel, Good::Hydrocarbons, Good::Iron];
/// Накопления сверх тех, что у новичка: сосед здесь давно.
pub const NEIGHBOUR_MONEY: i64 = 45_000;
/// Сколько сосед не отдаст никому.
pub const KEEP_WATER: Mass = Mass::tons(5);
pub const KEEP_FUEL: Mass = Mass::tons(5);
pub const KEEP_BREATH_DAYS: i64 = 60;
/// Столько ждут возврата спокойно. Потом напоминают и больше не дают.
pub const DEBT_TIME: Time = 120 * DAY;
/// Сосед ждёт ответа столько, а снова попросит не раньше, чем через столько.
pub const ASK_WAIT: Time = 20 * DAY;
pub const ASK_AGAIN: Time = 60 * DAY;
/// Обида проходит на одну ступень за это время.
pub const GRUDGE_TIME: Time = 90 * DAY;
/// В среднем раз в столько суток у соседа текут баки. Дышать остаётся на столько.
pub const LEAK_EVERY_DAYS: i64 = 150;
pub const LEAK_LEAVES_DAYS: i64 = 40;
/// Сосед смотрит на пульт раз в столько.
pub const NEIGHBOUR_LOOKS: Time = 6 * HOUR;

// --- Радар ---

/// Противометеоритный радар видит недалеко, м.
pub const RADAR_RANGE: i64 = 20_000_000;

// --- Пираты ---

/// Новичка не трогают столько времени.
pub const RAID_QUIET: Time = 60 * DAY;
/// За столько до первой опасности Церера предупреждает. Столько же покоя достаётся партии, начатой до пиратов.
pub const RAID_NOTICE: Time = 30 * DAY;
/// Нападения в среднем раз в столько суток, если старатель не беден и не богат.
pub const RAID_EVERY: i64 = 100;
/// Груз и известность обычного старателя, кр.
pub const USUAL_WEALTH: i64 = 100_000;
/// Известность убывает за сутки на одну такую часть.
pub const FAME_DAYS: i64 = 60;
/// Насколько известнее становится тот, кто откупился, кр.
pub const YIELD_FAME: i64 = 100_000;
/// Насколько известнее становится покупатель термоядерного двигателя, кр.
pub const FUSION_FAME: i64 = 500_000;
/// На комбайн, который работает вдали, нападают в одном случае из стольких.
pub const AMBUSH_ONE_IN: i64 = 3;
/// Сколько пираты летят к модулю (от и до).
pub const RAID_FLIGHT: (Time, Time) = (3 * DAY, 6 * DAY);
/// Чёрная краска и форма корпуса гасят отражение на 40 дБ, это вдесятеро укорачивает дальность радара, м.
pub const RADAR_RANGE_BLACK: i64 = RADAR_RANGE / 10;
/// На таком расстоянии обзор неба замечает холодный корпус, м.
pub const COLD_ROCK_RANGE: i64 = 300_000_000;
/// Решимость (от и до): сколько пираты вытерпят.
pub const PIRATE_GRIT: (i64, i64) = (5, 14);
pub const PIRATE_HOLD: Mass = Mass::tons(20);

/// Залп лазера: 1 МВт целую минуту при КПД 40%, Дж.
pub const LASER_ENERGY: i64 = 40 * KWH;
/// Дальше луч слишком широк, м.
pub const LASER_RANGE: i64 = 100_000;
/// Лазер остывает: больше половины энергии остаётся в нём самом.
pub const LASER_COOLING: Time = 3 * MINUTE;
/// Попадание, если огонь разрешён, %.
pub const LASER_HIT: i64 = 50;
pub const LASER_FRIGHT: i64 = 1;
/// Меткость без разрешения, % от обычной.
pub const UNCONFIRMED: i64 = 65;

/// Болванка: 2 кг железа на 3 км/с – 9 МДж, при КПД 50% – 5 кВт·ч.
pub const SLUG_SPEED: i64 = 3000;
pub const SLUG_ENERGY: i64 = 5 * KWH;
pub const SLUG_RANGE: i64 = 50_000;
/// С какого расстояния стреляет дежурная система: с разрешением и без него, м.
pub const SLUG_RANGE_SURE: i64 = 20_000;
pub const SLUG_RANGE_ALONE: i64 = 25_000;
pub const GUN_RELOAD: Time = MINUTE;
/// Попадание по цели, которая не может уклониться, если огонь разрешён, %.
pub const SLUG_HIT: i64 = 90;
pub const SLUG_FRIGHT: i64 = 2;
/// Половина корабля, мм. Ушёл дальше – болванка пролетит мимо.
pub const SHIP_HALF_SIZE_MM: i64 = 5_000;
/// Выстрел в упор задевает свой узел, %.
pub const OWN_NODE_RISK: i64 = 25;

pub const FIRST_SLUGS: i64 = 12;
pub const CAST_SLUGS: i64 = 6;
pub const CAST_IRON: Mass = Mass::kg(12);
pub const CAST_TIME: Time = DAY;

/// Ответный огонь: как часто, с каким успехом (%) и сколько узлов ломают самое большее.
pub const THEIR_RELOAD: Time = 3 * MINUTE;
pub const THEIR_HIT: i64 = 15;
pub const THEIR_LIMIT: i64 = 2;
/// Ответ на выстрел вслед, %.
pub const THEIR_ANSWER: i64 = 40;

/// За столько до абордажа пираты грозят ещё раз.
pub const THREAT_AGAIN: Time = 30 * MINUTE;
/// За столько до абордажа система напоминает, что по людям не стреляет. Лазер достаёт за 13 минут до него.
pub const HOLD_FIRE: [Time; 3] = [45 * MINUTE, 25 * MINUTE, 16 * MINUTE];

/// Столько пираты режут люк.
pub const BOARDING_TIME: Time = 10 * MINUTE;
/// Вероятность погибнуть, если пираты вошли ненапуганными, %.
pub const BOARDING_DEATH: i64 = 30;
/// Подбитый вдогонку корабль сдаётся, %.
pub const CAPTURE_LUCK: i64 = 3;
pub const PIRATE_SHIP_PRICE: i64 = 75_000;

/// Комбайн отстреливается сам: сколько заряда на это нужно, Дж, и вероятность отбиться с ним и без него, %.
pub const AMBUSH_ENERGY: i64 = 3 * LASER_ENERGY;
pub const REPEL_ARMED: i64 = 50;
pub const REPEL_EMPTY: i64 = 20;
/// Не отбился, а у старателя есть ещё комбайн: угоняют, %.
pub const STEAL_LUCK: i64 = 50;
