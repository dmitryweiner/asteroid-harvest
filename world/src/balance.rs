//! Все числа баланса. Физика проверена расчётом (см. план и тесты), менять её – только с новым расчётом.

use crate::rocks::RockKind;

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
