//! Добрые новости Цереры: слова к тому, что посчитал мир.

use world::{CityNews, Good, Promo, Time};

use crate::format::{amount, capitalize, good, number, short_duration};
use crate::journal::Tone;

/// «1 житель», «3 жителя», «9 жителей».
fn plural(count: i64, [one, few, many]: [&str; 3]) -> String {
    let word = match (count % 10, count % 100) {
        (_, 11..=14) => many,
        (1, _) => one,
        (2..=4, _) => few,
        _ => many,
    };
    format!("{} {word}", number(count))
}

/// Что строят из сданного железа, по порядку и по кругу.
const BUILDINGS: [&str; 12] = [
    "открыт каток. Лёд свой, тяжесть маленькая, тройной прыжок получается у всех",
    "построена школа. Первый урок – труд: дети сами закрутили последний болт",
    "заработала вторая теплица. К праздникам обещают огурцы, и не из принтера",
    "открыт детский сад «Астероидик». Тихий час официально приравнен к невесомости",
    "сдан новый жилой купол. Из каждого окна видны звёзды, кроме одного: там вход в столовую",
    "построена больница. Пока пустует, и все этим гордятся",
    "открыт бассейн. Волна стоит по полминуты, спасатель успевает дочитать страницу",
    "запущен ещё один датацентр. Он первым делом поздравил всех, кто добывал для него железо",
    "открыта библиотека с настоящими бумажными книгами. Запись на «Солярис» – до весны",
    "построен театр. На премьере Чехова ружьё выстрелило, герметичность не пострадала",
    "проложена трамвайная линия. Трамвай ходит по кругу, зато вокруг света",
    "открыт парк. Берёзы в нём вырастут до тридцати метров: им ничто не мешает",
];

pub fn phrase(news: &CityNews, now: Time) -> (String, Tone) {
    let text = match news {
        CityNews::Born { count, population } => {
            let born = plural(*count, ["новый житель", "новых жителя", "новых жителей"]);
            let all = number(*population);
            // Выбор зависит от времени, чтобы соседние недели звучали по-разному.
            match now / world::DAY / 7 % 4 {
                0 => format!("За неделю на Церере родилось: {born}. Теперь нас {all}"),
                1 => format!(
                    "В роддоме пополнение: {born}. Все весят как перышко, но это Церера. Нас уже {all}"
                ),
                2 => format!("Поздравляем родителей! За неделю – {born}. Население города {all}"),
                _ => format!("За неделю – {born}. Кричат громко, на орбите слышно. Нас {all}"),
            }
        }
        CityNews::Delivered { all, yours } => {
            let sum = |stock: &world::Stock| {
                let metals = [Good::Iron, Good::Nickel];
                metals.map(|what| amount(what, stock[what])).join(" и ")
            };
            let mine: Vec<String> = yours.iter().map(|(what, mass)| amount(what, mass)).collect();
            let tail = if mine.is_empty() {
                "Спасибо всем!".into()
            } else {
                format!("Ваш вклад – {}. Спасибо, на вас всё держится", mine.join(", "))
            };
            format!("За месяц старатели сдали {}. {tail}", sum(all))
        }
        CityNews::Built { number } => {
            format!("Из железа старателей: {}", BUILDINGS[*number as usize % BUILDINGS.len()])
        }
        CityNews::Promo(Promo { good: what, percent, until }) => {
            let left = short_duration(until - now);
            format!(
                "Акция! {} берём на {percent}% дороже, ещё {left}. Копайте на здоровье",
                capitalize(good(*what))
            )
        }
        CityNews::PromoOver { good: what } => {
            let text =
                format!("Акция закончилась, {} берём по обычной цене. Спасибо всем, кто успел", good(*what));
            return (text, Tone::Calm);
        }
    };
    (text, Tone::Good)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_agree_with_words() {
        let words = ["житель", "жителя", "жителей"];
        let said = |count| plural(count, words);
        assert_eq!(
            [1, 3, 9, 11, 14, 21, 122].map(said),
            ["1 житель", "3 жителя", "9 жителей", "11 жителей", "14 жителей", "21 житель", "122 жителя"]
        );
    }

    #[test]
    fn good_news_is_brief() {
        for number in 0..BUILDINGS.len() as i64 {
            let (text, _) = phrase(&CityNews::Built { number }, 0);
            assert!(text.chars().count() <= 130, "{text}");
        }
        let promo = Promo { good: Good::Nickel, percent: 35, until: 40 * world::DAY };
        assert_eq!(
            phrase(&CityNews::Promo(promo), 0).0,
            "Акция! Никель берём на 35% дороже, ещё 40 сут. Копайте на здоровье"
        );
    }
}
