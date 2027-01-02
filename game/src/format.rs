//! Числа, единицы и названия для игрока.

use world::{
    DAY, Drive, Good, HOUR, Location, MINUTE, Mass, Node, Place, RockId, RockKind, ShipKind, ShipView, Time,
    Upgrade, View,
};

/// `1234567` → `1 234 567`.
pub fn number(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(' ');
        }
        text.push(digit);
    }
    if value < 0 { format!("-{text}") } else { text }
}

pub fn money(value: i64) -> String {
    format!("{} кр", number(value))
}

/// Десятые доли через запятую.
fn tenths(value: i64) -> String {
    if value % 10 == 0 { number(value / 10) } else { format!("{},{}", number(value / 10), value % 10) }
}

pub fn mass(mass: Mass) -> String {
    let kg = mass.whole_kg();
    if kg < 1000 { format!("{kg} кг") } else { format!("{} т", tenths(kg / 100)) }
}

/// Масса с округлением вверх: «выбросить 12,9 т» должно хватить.
pub fn mass_up(value: Mass) -> String {
    let step = if value.whole_kg() < 1000 { 1 } else { 100 };
    mass(Mass::kg((value.whole_kg() / step + 1) * step))
}

pub fn distance(metres: i64) -> String {
    let km = metres / 1000;
    if km < 1000 {
        format!("{km} км")
    } else if km < 1_000_000 {
        format!("{} тыс. км", km / 1000)
    } else if km < 1_000_000_000 {
        format!("{} млн км", tenths(km / 100_000))
    } else {
        format!("{} млрд км", tenths(km / 100_000_000))
    }
}

pub fn duration(time: Time) -> String {
    let (days, hours, minutes) = (time / DAY, time % DAY / HOUR, time % HOUR / MINUTE);
    match (days, hours) {
        (0, 0) => format!("{minutes} мин"),
        (0, _) if minutes == 0 => format!("{hours} ч"),
        (0, _) => format!("{hours} ч {minutes} мин"),
        (_, 0) => format!("{days} сут"),
        _ => format!("{days} сут {hours} ч"),
    }
}

/// Точно до секунды: в бою минуты – это долго.
pub fn seconds(time: Time) -> String {
    if time < MINUTE {
        format!("{time} с")
    } else {
        format!("{} мин {} с", time / MINUTE, time % MINUTE)
    }
}

/// Коротко, для узких панелей: только старшая единица.
pub fn short_duration(time: Time) -> String {
    if time >= DAY {
        format!("{} сут", time / DAY)
    } else if time >= HOUR {
        format!("{} ч", time / HOUR)
    } else {
        format!("{} мин", time / MINUTE)
    }
}

/// Время суток. Первые сутки – первые, а не нулевые.
pub fn clock(time: Time) -> String {
    format!("{:02}:{:02}", time % DAY / HOUR, time % HOUR / MINUTE)
}

pub fn day(time: Time) -> i64 {
    time / DAY + 1
}

pub fn good(good: Good) -> &'static str {
    match good {
        Good::Iron => "железо",
        Good::Nickel => "никель",
        Good::Hydrocarbons => "углеводороды",
        Good::Water => "вода",
        Good::Methane => "метан",
        Good::Oxygen => "кислород",
    }
}

/// Сколько чего: «5 т железа».
pub fn amount(kind: Good, value: Mass) -> String {
    format!("{} {}", mass(value), genitive(kind))
}

/// Чего: «железа».
pub fn genitive(good: Good) -> &'static str {
    match good {
        Good::Iron => "железа",
        Good::Nickel => "никеля",
        Good::Hydrocarbons => "углеводородов",
        Good::Water => "воды",
        Good::Methane => "метана",
        Good::Oxygen => "кислорода",
    }
}

pub fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |first| first.to_uppercase().collect::<String>() + chars.as_str())
}

pub fn node(node: Node) -> &'static str {
    match node {
        Node::Panels => "солнечные панели",
        Node::Engine => "двигатель",
        Node::Drill => "бур",
        Node::Processor => "переработчик",
        Node::Transmitter => "передатчик",
    }
}

/// Какой двигатель: «ионный».
pub fn engine(drive: Drive) -> &'static str {
    match drive {
        Drive::Methane => "метановый",
        Drive::Ion => "ионный",
        Drive::Fusion => "термоядерный",
    }
}

/// Чем дополнили комбайн.
pub fn upgrade(what: Upgrade) -> &'static str {
    match what {
        Upgrade::Hold => "дополнительный трюм",
        Upgrade::Tank => "дополнительные баки",
    }
}

/// Чем заправляют такой двигатель: «горючего» или «воды».
pub fn fuel_of(drive: Drive) -> &'static str {
    if drive.burns_water() { "воды" } else { "горючего" }
}

pub fn rock(id: RockId) -> String {
    format!("A-{}", id.0)
}

pub fn rock_kind(kind: Option<RockKind>) -> &'static str {
    match kind {
        None => "состав неизвестен",
        Some(RockKind::DryCarbon) => "углистый сухой",
        Some(RockKind::RichCarbon) => "углистый богатый",
        Some(RockKind::Stony) => "каменный",
        Some(RockKind::Metal) => "железо-никелевый",
        Some(RockKind::Icy) => "ледяной",
    }
}

pub fn ship(ship: &ShipView) -> &str {
    match ship.kind {
        ShipKind::Module => "Модуль",
        ShipKind::Harvester => &ship.name,
    }
}

/// Дом – это место, где модуль стоит или куда летит.
fn is_home(view: &View, place: Place) -> bool {
    match &view.module().report.location {
        Location::At(home) => *home == place,
        Location::Flying(leg) => leg.bound == place,
    }
}

/// Куда: «домой», «на Цереру», «к A-4471».
pub fn toward(view: &View, place: Place, for_module: bool) -> String {
    match place {
        _ if !for_module && is_home(view, place) => "домой".into(),
        Place::Ceres => "на Цереру".into(),
        Place::Rock(id) => format!("к {}", rock(id)),
        Place::Void(_) => "в пустоту".into(),
    }
}

/// Где: «дома», «на Церере», «у A-4471».
pub fn at(view: &View, place: Place, for_module: bool) -> String {
    match place {
        _ if !for_module && is_home(view, place) => "дома".into(),
        Place::Ceres => "на Церере".into(),
        Place::Rock(id) => format!("у {}", rock(id)),
        Place::Void(_) => "в пустоте".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_well() {
        assert_eq!(number(1_234_567), "1 234 567");
        assert_eq!(number(-15_000), "-15 000");
        assert_eq!(number(0), "0");
        assert_eq!(mass(Mass::kg(350)), "350 кг");
        assert_eq!(mass(Mass::kg(12_440)), "12,4 т");
        assert_eq!(mass(Mass::tons(20)), "20 т");
        assert_eq!(mass_up(Mass::kg(12_831)), "12,9 т");
        assert_eq!(mass_up(Mass::kg(350)), "351 кг");
        assert_eq!(distance(412_600_000), "412 тыс. км");
        assert_eq!(distance(1_050_000_000), "1 млн км");
        assert_eq!(distance(1_150_000_000), "1,1 млн км");
    }

    #[test]
    fn durations_read_well() {
        assert_eq!(duration(3 * DAY + 4 * HOUR + 59), "3 сут 4 ч");
        assert_eq!(duration(2 * HOUR), "2 ч");
        assert_eq!(duration(5 * HOUR + 12 * MINUTE), "5 ч 12 мин");
        assert_eq!(duration(30), "0 мин");
        assert_eq!((day(0), clock(DAY + 6 * HOUR + 12 * MINUTE)), (1, "06:12".into()));
    }
}
