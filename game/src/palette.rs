//! Цвета пульта. Окна, рамки и основной текст серые, цветом отмечены имена, товары, деньги и кнопки.
//!
//! Цвета – из 256, они есть почти в любом терминале. Всё важное понятно и без цвета.

use ratatui::style::{Color, Style, Stylize};
use ratatui::text::Span;
use world::Good;

use crate::format::{genitive, good};
use crate::neighbours;
use crate::portrait::good_look;

pub const MONEY: Color = Color::Indexed(220);
/// Клавиша в подсказке.
pub const KEY: Color = Color::Indexed(222);
pub const OXYGEN: Color = Color::Indexed(81);
pub const CHARGE: Color = Color::Indexed(149);
pub const FUEL: Color = Color::Indexed(75);
/// Строка меню: выбранная и та, на которую показывает мышь.
pub const SELECTED: Style = Style::new().fg(Color::Indexed(231)).bg(Color::Indexed(25));
pub const HOVER: Style = Style::new().fg(Color::Indexed(231)).bg(Color::Indexed(238));

/// Скорость времени: чем быстрее, тем горячее.
pub const SPEED: [Color; 5] =
    [Color::Indexed(151), Color::Indexed(114), Color::Indexed(221), Color::Indexed(215), Color::Indexed(209)];

/// Имена комбайнов: у каждого свой цвет, и он не меняется.
const SHIPS: [Color; 7] = [
    Color::Indexed(80),
    Color::Indexed(141),
    Color::Indexed(216),
    Color::Indexed(120),
    Color::Indexed(111),
    Color::Indexed(228),
    Color::Indexed(175),
];

/// Цвет отправителя в журнале и имени корабля где угодно.
pub fn voice(source: &str) -> Color {
    match source {
        "Церера" => Color::LightMagenta,
        "Модуль" => Color::Indexed(153),
        "Радар" => Color::Indexed(77),
        "Телескоп" => Color::Indexed(105),
        "Пушки" => Color::Indexed(208),
        "Принтер" | "Переработчик" => Color::Indexed(137),
        "Эфир" => Color::Indexed(109),
        "Сосед" => Color::LightGreen,
        _ => neighbours::color_of(source).unwrap_or_else(|| {
            let sum = source.bytes().fold(0_usize, |sum, byte| sum * 31 + byte as usize);
            SHIPS[sum % SHIPS.len()]
        }),
    }
}

/// Раскрашивает в строке товары и деньги, остальное не трогает.
pub fn tint(text: &str, base: Style) -> Vec<Span<'static>> {
    let words: Vec<&str> = text.split(' ').collect();
    let mut colours: Vec<Option<Color>> = words.iter().map(|word| good_in(word)).collect();
    for (index, word) in words.iter().enumerate() {
        if word.trim_end_matches(['.', ',', ':', '!', ')']) == "кр" {
            colours[index] = Some(MONEY);
            // «1 985 000 кр» – это четыре слова.
            for before in (0..index).rev().take_while(|before| is_number(words[*before])) {
                colours[before] = Some(MONEY);
            }
        }
    }
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (index, (word, colour)) in words.iter().zip(colours).enumerate() {
        let style = colour.map_or(base, |colour| base.fg(colour));
        let gap = if index + 1 < words.len() { " " } else { "" };
        match spans.last_mut() {
            Some(last) if last.style == style => last.content.to_mut().push_str(&format!("{word}{gap}")),
            _ => spans.push(Span::styled(format!("{word}{gap}"), style)),
        }
    }
    spans
}

fn is_number(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|sign| sign.is_ascii_digit() || sign == '-')
}

fn good_in(word: &str) -> Option<Color> {
    let word = word.trim_matches(|sign: char| !sign.is_alphabetic()).to_lowercase();
    Good::ALL.into_iter().find(|one| word == good(*one) || word == genitive(*one)).map(|one| good_look(one).1)
}

/// Клавиша и что она делает: клавиша яркая.
pub fn hint(key: &str, text: &str, hovered: bool) -> [Span<'static>; 2] {
    let text = if hovered { text.to_string().fg(Color::White) } else { text.to_string().fg(Color::Gray) };
    [key.to_string().fg(KEY), text]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coloured(text: &str) -> Vec<(String, Option<Color>)> {
        let spans = tint(text, Style::new());
        spans.into_iter().map(|span| (span.content.to_string(), span.style.fg)).collect()
    }

    #[test]
    fn money_and_goods_are_painted_and_nothing_is_lost() {
        let text = "Тонна железа стоит 1 250 кр, а вода 50 кр.";
        let parts = coloured(text);
        assert_eq!(parts.iter().map(|(part, _)| part.as_str()).collect::<String>(), text);
        assert!(parts.contains(&("1 250 кр, ".into(), Some(MONEY))), "{parts:?}");
        assert!(parts.contains(&("железа ".into(), Some(Color::Yellow))), "{parts:?}");
        assert_eq!(coloured("Просто текст, 15 сут").len(), 1);
    }

    #[test]
    fn senders_differ() {
        let names =
            ["Церера", "Модуль", "Радар", "Телескоп", "Пушки", "Принтер", "Эфир", "Сосед", "Зоя", "Рита"];
        for (number, name) in names.iter().enumerate() {
            assert!(names[..number].iter().all(|other| voice(other) != voice(name)), "{name}");
        }
        assert_eq!(voice("YOLO812"), voice("YOLO812"));
    }
}
