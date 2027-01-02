//! Соседи: как их зовут и что они говорят. Кто из них жив и что делает, знает мир.

use ratatui::style::Color;
use world::{Aid, Gossip, Mass, Time, balance::NEIGHBOUR_GOALS};

use crate::format::{amount, duration, mass};
use crate::journal::Tone;

/// Характер соседа. В словах `{}` – то, о чём речь: «2 т воды».
pub struct Persona {
    pub name: &'static str,
    /// Кем был на Земле.
    pub was: &'static str,
    pub color: Color,
    she: bool,
    hello: &'static str,
    asks: &'static str,
    gave: &'static str,
    sends: &'static str,
    thanks: &'static str,
    reminds: &'static str,
}

const PERSONAS: [Persona; NEIGHBOUR_GOALS.len()] = [
    Persona {
        name: "Семёныч",
        was: "Бывший системный администратор. Уверен, что астероид надо выключить и включить",
        color: Color::Indexed(179),
        she: false,
        hello: "Сосед? Ну, здравствуй. Если что сломается, сперва выключи и включи. Потом зови",
        asks: "Тут такое дело. Бэкапов нет, а запасы кончились. Одолжи {}, верну",
        gave: "Ладно, сам перезагрузился. Просьбу снимаю. Но в логах осталось",
        sends: "{}? Найдётся. Отправил, подпиши как-нибудь, чтобы не потерялось",
        thanks: "Дошло без потерь пакетов: {}. Спасибо, сосед",
        reminds: "В логах висит долг: {}. Я не тороплю, но логи ротируются",
    },
    Persona {
        name: "Зоя",
        was: "Бывшая тестировщица. Проверяет скафандр дважды, соседей – трижды",
        color: Color::Indexed(213),
        she: true,
        hello: "Здравствуйте, я теперь рядом живу. Уже нашла в вашем астероиде четыре дефекта",
        asks: "Воспроизвела неприятность: запасы кончились. Одолжите {}? Верну, есть свидетели",
        gave: "Не дождалась. Закрываю с пометкой «не воспроизводится». Но я записала",
        sends: "{}? Проверила, не протекает. Комбайн вылетел, ждите",
        thanks: "{} – получено, пересчитано, сходится. Спасибо вам большое",
        reminds: "Напоминаю про открытый дефект: {}. Серьёзность пока низкая",
    },
    Persona {
        name: "Аркадий",
        was: "Бывший менеджер продукта. Астероид называет платформой, а камни – фичами",
        color: Color::Indexed(117),
        she: false,
        hello: "Коллеги, привет! Рад быть в одном Поясе. Давайте синхронизируемся раз в полгода",
        asks: "Есть запрос: нужно {}. Приоритет высокий, дышать хочется уже в этом квартале",
        gave: "Окей, закрыли запрос своими силами. Ретроспективу проведу молча",
        sends: "{}? Берём в работу. Комбайн уже в пути, держу в курсе",
        thanks: "{} – это прямо ценность. Спасибо, вы лучший стейкхолдер",
        reminds: "По дорожной карте вы возвращаете {}. Дорожная карта была в прошлом месяце",
    },
    Persona {
        name: "Рита",
        was: "Бывший дизайнер. Покрасила свой модуль и теперь ждёт, что кто-нибудь это увидит",
        color: Color::Indexed(150),
        she: true,
        hello: "Привет, сосед! Какой у вас милый серый астероид. Не хотите оттенок потеплее?",
        asks: "У меня пусто, и это не минимализм. Одолжите {}? Верну и перевяжу ленточкой",
        gave: "Справилась. Но осадок остался, такого грязно-бежевого оттенка",
        sends: "{}? Конечно! Комбайн вылетел, я нарисовала на нём цветок",
        thanks: "{}! Какая прелесть. Поставлю на видное место. Спасибо!",
        reminds: "{} вы мне ещё не вернули. Композиция без этого разваливается",
    },
];

pub fn persona(number: usize) -> &'static Persona {
    &PERSONAS[number % PERSONAS.len()]
}

/// Цвет имени, если это имя соседа.
pub fn color_of(name: &str) -> Option<Color> {
    PERSONAS.iter().find(|persona| persona.name == name).map(|persona| persona.color)
}

/// «2 т воды», «200 кг кислорода», «5 т горючего».
pub fn aid(what: Aid, value: Mass) -> String {
    match what {
        Aid::Water => amount(world::Good::Water, value),
        Aid::Oxygen => amount(world::Good::Oxygen, value),
        Aid::Fuel => format!("{} горючего", mass(value)),
    }
}

/// Чего попросить: «воды».
pub fn aid_name(what: Aid) -> &'static str {
    match what {
        Aid::Water => "воды",
        Aid::Oxygen => "кислорода",
        Aid::Fuel => "горючего",
    }
}

/// Запись в журнале: от кого, что и насколько это важно.
pub fn phrase(number: usize, what: &Gossip, now: Time) -> (String, String, Tone) {
    let one = persona(number);
    let end = |he: &str, she: &str| if one.she { she.to_string() } else { he.to_string() };
    let say = |words: &str, kind: Aid, value: Mass| words.replace("{}", &aid(kind, value));
    let (text, tone) = match what {
        Gossip::Hello => (one.hello.into(), Tone::Good),
        Gossip::Asks(request) => (say(one.asks, request.aid, request.mass) + ". Соседи – N", Tone::Bad),
        Gossip::Gave => (one.gave.into(), Tone::Bad),
        Gossip::Sends { aid, mass, arrive } => {
            (format!("{}. Лететь {}", say(one.sends, *aid, *mass), duration(arrive - now)), Tone::Good)
        }
        Gossip::Brought { aid: kind, mass: value, left } => {
            let owe = if left == value {
                String::new()
            } else {
                format!(". Всего за вами {}", aid(*kind, *left))
            };
            (
                format!("Мой комбайн у вас, привёз {}{owe}. Вернёте, когда сможете", aid(*kind, *value)),
                Tone::Good,
            )
        }
        Gossip::Repaid { aid: kind, mass: value, left } => {
            let rest = if left.is_zero() {
                "Мы в расчёте".into()
            } else {
                format!("За мной ещё {}", aid(*kind, *left))
            };
            (format!("Возвращаю долг: {}. {rest}", aid(*kind, *value)), Tone::Good)
        }
        Gossip::Thanks { aid: kind, mass: value, owes } => {
            let rest =
                if owes.is_zero() { String::new() } else { format!(". За мной {}", aid(*kind, *owes)) };
            (say(one.thanks, *kind, *value) + &rest, Tone::Good)
        }
        Gossip::Reminds { aid, mass } => (say(one.reminds, *aid, *mass), Tone::Bad),
        Gossip::BoughtHarvester => (
            end("Купил второй комбайн. Теперь спорю с двумя", "Купила второй комбайн. Теперь спорю с двумя"),
            Tone::Calm,
        ),
        Gossip::Robbed => (
            end(
                "Меня ограбили. Склад пуст, сам цел. Берегитесь",
                "Меня ограбили. Склад пуст, сама цела. Берегитесь",
            ),
            Tone::Bad,
        ),
        Gossip::FoughtOff => (
            end(
                "Отбился от пиратов. У меня валенок упал, код 114",
                "Отбилась от пиратов. У меня валенок упал, код 114",
            ),
            Tone::Good,
        ),
        Gossip::Died { killed } => {
            let text = if *killed {
                format!("{} больше не отвечает. Последним в канале был стук в люк", one.name)
            } else {
                format!("{} больше не отвечает. Кислород в модуле кончился", one.name)
            };
            return ("Церера".into(), text, Tone::Deadly);
        }
    };
    (one.name.into(), text, tone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::Request;

    #[test]
    fn everybody_speaks_in_their_own_way_and_briefly() {
        let (aid, mass) = (Aid::Oxygen, Mass::kg(200));
        let said = [
            Gossip::Hello,
            Gossip::Asks(Request { aid, mass, until: 0 }),
            Gossip::Gave,
            Gossip::Sends { aid, mass, arrive: 600_000 },
            Gossip::Thanks { aid, mass, owes: mass },
            Gossip::Reminds { aid, mass },
        ];
        for what in said {
            let texts: std::collections::BTreeSet<String> =
                (0..PERSONAS.len()).map(|number| phrase(number, &what, 0).1).collect();
            assert_eq!(texts.len(), PERSONAS.len(), "{what:?}");
            for text in texts {
                assert!(!text.contains("{}") && text.chars().count() <= 130, "{text}");
            }
        }
    }

    #[test]
    fn colours_are_different() {
        let colours: Vec<_> = PERSONAS.iter().map(|one| color_of(one.name).unwrap()).collect();
        for (number, colour) in colours.iter().enumerate() {
            assert!(!colours[..number].contains(colour));
        }
        assert_eq!(color_of("Церера"), None);
    }
}
