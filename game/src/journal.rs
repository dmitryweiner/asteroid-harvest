//! Журнал: превращает события мира во фразы.

use serde::{Deserialize, Serialize};
use world::{DAY, Failure, HOUR, News, Node, Purchase, Refusal, RockKind, ShipId, ShipKind, Time, View};

use crate::format::*;

/// Насколько запись важна. От этого зависит только цвет.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tone {
    Calm,
    Good,
    Bad,
    Deadly,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub time: Time,
    pub source: String,
    pub text: String,
    pub tone: Tone,
}

/// Столько записей помнит журнал.
const MEMORY: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Journal(Vec<Entry>);

impl Journal {
    pub fn entries(&self) -> &[Entry] {
        &self.0
    }

    pub fn write(&mut self, time: Time, source: &str, text: impl Into<String>, tone: Tone) {
        if self.0.len() >= MEMORY {
            self.0.drain(..MEMORY / 10);
        }
        self.0.push(Entry { time, source: source.into(), text: text.into(), tone });
    }

    pub fn news(&mut self, view: &View, time: Time, news: &News) {
        let (source, text, tone) = phrase(view, time, news);
        self.write(time, &source, text, tone);
    }

    pub fn greet(&mut self) {
        let lines = [
            ("Церера", "Добро пожаловать в Пояс. Дополнительная верификация мясным интеллектом начата."),
            ("Модуль", "Кислорода на складе много, но почти весь он – часть горючего."),
            ("YOLO812", "Готов копать. Под нами вода и углеводороды, а никель где-то рядом. Где – не знаю."),
        ];
        for (source, text) in lines {
            self.write(0, source, text, Tone::Calm);
        }
    }
}

/// Раз в сутки, в разное время, приборы сообщают, что ничего не произошло.
pub fn small_talk(time: Time) -> Option<(&'static str, &'static str)> {
    let day = time / DAY;
    // Час зависит от суток, чтобы записи не шли по расписанию.
    let hour = (day * 7 + 5) % 24;
    (time % DAY == hour * HOUR + 17 * 60).then(|| SMALL_TALK[(day * 5 % SMALL_TALK.len() as i64) as usize])
}

const SMALL_TALK: [(&str, &str); 18] = [
    ("Радар", "Чисто"),
    ("Радар", "По-прежнему чисто"),
    ("Церера", "Опрос об удовлетворённости перелётами продлён: никто не долетел"),
    ("Радар", "Чисто"),
    ("Телескоп", "Звёзды на месте, все пересчитаны"),
    ("Радар", "Пылинка. Прошла мимо"),
    ("Церера", "Напоминаем: валенки на пульте не хранить"),
    ("Радар", "Чисто"),
    ("Модуль", "Скрипит, но в пределах нормы"),
    ("Радар", "Метеорит. Передумал"),
    ("Церера", "Для старателей проводится вебинар о выгорании. Начало через три недели"),
    ("Радар", "Чисто"),
    ("Телескоп", "На объектив что-то село. Уже улетело"),
    ("Модуль", "Чай остыл"),
    ("Радар", "Чисто. Даже слишком"),
    ("Церера", "Ваше мнение важно для нас. Оно поставлено в очередь"),
    ("Радар", "Ничего. Очень много ничего"),
    ("Модуль", "До ближайшего соседа всё ещё неделя"),
];

pub fn failure(why: Failure) -> &'static str {
    match why {
        Failure::NoFuel => "Горючего не хватает, никуда не лечу",
        Failure::NothingToMine => "Здесь этого нет. Просто камень",
        Failure::NobodyHome => "Прилетел домой, а дома нет",
        Failure::NothingToLoad => "Грузить нечего",
        Failure::NoPart => "Нужной запчасти на складе нет",
        Failure::BrokenEngine => "Пробный пуск не удался, остаюсь на месте",
        Failure::BrokenDrill => "Бур не работает, копать нечем",
        Failure::ShipNotFound => "Выручать некого: здесь никого нет",
        Failure::RockNotFound => "Астероида нет ни здесь, ни рядом. Данные устарели",
    }
}

/// Почему команда не принята.
pub fn refusal(why: Refusal) -> &'static str {
    match why {
        Refusal::UnknownShip => "Такого корабля у вас нет",
        Refusal::UnknownRock => "Такого астероида в каталоге нет",
        Refusal::TooFar => "Слишком далеко, ничего не разобрать",
        Refusal::WrongShip => "Этот корабль такого не умеет",
        Refusal::NoMoney => "Денег не хватает. В долг Церера не даёт",
        Refusal::NotForSale => "Такого не продают",
        Refusal::NoRadio => "Связи нет: молчит передатчик или села батарея",
        Refusal::Dead => "Поздно",
        Refusal::Busy => "Принтер занят",
        Refusal::NoMaterials => "Не хватает железа, никеля или углеводородов",
        Refusal::NoPart => "Нужной запчасти рядом нет",
        Refusal::NotTogether => "Корабль слишком далеко",
        Refusal::NotOnCeres => "Для этого надо быть на Церере",
        Refusal::Nothing => "Брать нечего",
    }
}

fn broken(node: Node) -> &'static str {
    match node {
        Node::Panels => "Солнечные панели отказали, батарея больше не заряжается",
        Node::Engine => "Двигатель не запускается",
        Node::Drill => "Сломался бур",
        Node::Processor => "Переработчик встал: ни кислорода, ни метана",
        // Такой новости не бывает, но пусть фраза будет.
        Node::Transmitter => "Передатчик молчит",
    }
}

fn found(kind: RockKind) -> &'static str {
    match kind {
        RockKind::DryCarbon => "углистый, сухой. Просто камень",
        RockKind::RichCarbon => "углистый, богатый: вода и углеводороды",
        RockKind::Stony => "каменный. Просто камень",
        RockKind::Metal => "железо-никелевый!",
        RockKind::Icy => "ледяной. Воды много",
    }
}

fn phrase(view: &View, time: Time, news: &News) -> (String, String, Tone) {
    let known = |id: ShipId| view.ship(id).expect("новости приходят только от своих кораблей");
    let from = |id: ShipId| ship(known(id)).to_string();
    let is_module = |id: ShipId| known(id).kind == ShipKind::Module;
    let module = || "Модуль".to_string();
    let telescope = || "Телескоп".to_string();
    let ceres = || "Церера".to_string();
    use Tone::*;
    match news {
        News::Accepted { ship } if is_module(*ship) => (module(), "Принято".into(), Calm),
        News::Accepted { ship } => (from(*ship), "Принял".into(), Calm),
        News::Departed { ship, to, arrive } => {
            let to = toward(view, *to, is_module(*ship));
            (from(*ship), format!("Вылетел {to}, лететь {}", duration(arrive - time)), Calm)
        }
        News::Arrived { ship, place } => {
            (from(*ship), format!("Прилетел, стою {}", at(view, *place, is_module(*ship))), Calm)
        }
        News::Refueled { ship, mass: fuel, paid: 0 } => {
            let oxygen = view.breath_days;
            let text = format!("Взял {} горючего. Дышать вам осталось {}", mass(*fuel), days(oxygen));
            (from(*ship), text, if oxygen < 30 { Bad } else { Calm })
        }
        News::Refueled { ship, mass: fuel, paid } => {
            (from(*ship), format!("Заправил {} за {}", mass(*fuel), money(*paid)), Calm)
        }
        News::LowReturnFuel { ship } => {
            (from(*ship), "На обратный путь горючего не хватит. Просто чтобы вы знали".into(), Bad)
        }
        News::Mined { ship, good, mass } => (from(*ship), format!("Добыл {}", amount(*good, *mass)), Good),
        News::Exhausted { ship, good: what } => {
            (from(*ship), format!("Выбрал всё, {} здесь больше нет", genitive(*what)), Bad)
        }
        News::Loaded { ship } => (from(*ship), "Погрузился".into(), Calm),
        News::Unloaded { ship, cargo } => {
            let list: Vec<String> = cargo.iter().map(|(good, mass)| amount(good, mass)).collect();
            let text = if list.is_empty() {
                "Трюм пуст".into()
            } else {
                format!("Выгрузил {}", list.join(", "))
            };
            (from(*ship), text, Good)
        }
        News::Sold { good, mass, money: paid, .. } => {
            (ceres(), format!("Приняли {}, вам {}", amount(*good, *mass), money(*paid)), Good)
        }
        News::Done { ship } if is_module(*ship) => (module(), "Приехали".into(), Calm),
        News::Done { ship } => (from(*ship), "Приказ выполнен, жду следующего".into(), Calm),
        News::CycleDone { ship } => (from(*ship), "Круг закончен, начинаю новый".into(), Calm),
        News::Failed { ship, why } => (from(*ship), failure(*why).into(), Bad),
        News::RepeatStopped { ship } => (from(*ship), "Повторять задачу больше не буду".into(), Bad),
        News::BatteryDead { ship } if is_module(*ship) => {
            (module(), "Батарея села. Темно, радио молчит".into(), Deadly)
        }
        News::BatteryDead { ship } => (from(*ship), "Батарея садится, замолка".into(), Bad),
        News::Bought { what, money: paid } => {
            let text = match what {
                Purchase::Good(good, mass) => format!("Оплачено: {}, {}", amount(*good, *mass), money(*paid)),
                Purchase::Part(part) => format!("Оплачено: {}, {}", node(*part), money(*paid)),
                Purchase::Harvester => format!("Новый комбайн вылетел к вам, {}", money(*paid)),
            };
            let tail =
                if *what == Purchase::Harvester { "" } else { ". Груз ждёт на складе" };
            (ceres(), text + tail, Calm)
        }
        News::Introduced { ship } => {
            let name = from(*ship);
            (name.clone(), format!("Здравствуйте. Я {name}, исправен, вежлив и ещё никого тут не знаю"), Good)
        }
        News::Broken { ship, node } => (from(*ship), broken(*node).into(), Bad),
        News::Repaired { ship, node: what } => {
            (from(*ship), format!("Как новый узел: {}", node(*what)), Good)
        }
        News::Charged { ship } => (from(*ship), "Заряд получен, спасибо".into(), Good),
        News::Helped { ship, target } => {
            (from(*ship), format!("Нашёл {}, помог чем мог", from(*target)), Good)
        }
        News::Printed { node: what } => ("Принтер".into(), format!("Готово: {}", node(*what)), Good),
        News::ProcessorStarved => ("Переработчик".into(), "Сырьё кончилось, стою".into(), Bad),
        News::OxygenLow { days: left } => {
            let tone = if *left < 10 { Deadly } else { Bad };
            (module(), format!("Кислорода осталось на {}", days(*left)), tone)
        }
        News::Suffocated => (module(), "Кислород кончился".into(), Deadly),
        News::Searching { ship, rock: id } => {
            (from(*ship), format!("{} на месте нет, ищу поблизости", rock(*id)), Bad)
        }
        News::RockSeen { rock: id } => (telescope(), format!("{} найден, место уточнено", rock(*id)), Calm),
        News::SpectrumTaken { rock: id, kind } => {
            let tone = match kind {
                RockKind::DryCarbon | RockKind::Stony => Calm,
                _ => Good,
            };
            (telescope(), format!("{} – {}", rock(*id), found(*kind)), tone)
        }
        News::RockGone { rock: id } => {
            (telescope(), format!("{} из наших мест ушёл, вычёркиваю", rock(*id)), Calm)
        }
        News::HeatSeen { ship, warm: true } => {
            (telescope(), format!("Вижу {}: тёплый, живой", from(*ship)), Good)
        }
        News::HeatSeen { ship, warm: false } => {
            (telescope(), format!("Вижу {}: холодный, как камень", from(*ship)), Bad)
        }
        News::Surveyed { found: 0 } => (telescope(), "Обзор закончен, ничего нового".into(), Calm),
        News::Surveyed { found } => (telescope(), format!("Обзор закончен, новых камней: {found}"), Good),
    }
}

/// «1 сутки», «60 суток».
pub fn days(count: i64) -> String {
    if count % 10 == 1 && count % 100 != 11 {
        format!("{count} сутки")
    } else {
        format!("{count} суток")
    }
}
