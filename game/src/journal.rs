//! Журнал: превращает события мира во фразы.

use serde::{Deserialize, Serialize};
use world::{
    CityNews, DAY, Drive, Failure, HOUR, Mass, News, Node, Purchase, Refusal, RockKind, ShipId, Stock,
    Threat, Time, View, ballast_to_throw,
};

use crate::city;
use crate::format::*;
use crate::menu::picked;
use crate::neighbours;
use crate::planets;
use crate::settings::Settings;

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
    /// Добрая новость Цереры, её можно скрыть.
    #[serde(default)]
    pub city: bool,
}

/// Столько записей помнит журнал.
const MEMORY: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Journal(Vec<Entry>);

impl Journal {
    #[cfg(test)]
    pub fn entries(&self) -> &[Entry] {
        &self.0
    }

    /// То, что игрок не отключил в настройках. Скрытое остаётся в журнале и вернётся, если включить обратно.
    pub fn visible(&self, settings: &Settings) -> Vec<&Entry> {
        self.0
            .iter()
            .filter(|entry| {
                !hidden(settings, &entry.source, &entry.text) && (settings.good_news || !entry.city)
            })
            .collect()
    }

    pub fn write(&mut self, time: Time, source: &str, text: impl Into<String>, tone: Tone) {
        if self.0.len() >= MEMORY {
            self.0.drain(..MEMORY / 10);
        }
        self.0.push(Entry { time, source: source.into(), text: text.into(), tone, city: false });
    }

    pub fn news(&mut self, view: &View, time: Time, news: &News) {
        let (source, text, tone) = phrase(view, time, news);
        self.write(time, &source, text, tone);
        // Акция – это дело, её видно всегда.
        let business = |one: &CityNews| matches!(one, CityNews::Promo(_) | CityNews::PromoOver { .. });
        if let (News::City(one), Some(entry)) = (news, self.0.last_mut()) {
            entry.city = !business(one);
        }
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

/// Отключил ли игрок такую запись. Отключается только болтовня: продажу или ответ на сигнал бедствия видно всегда.
/// Болтовню узнаём по тексту, поэтому скрываются и шутки из давно начатой партии.
pub fn hidden(settings: &Settings, source: &str, text: &str) -> bool {
    let off = match source {
        "Эфир" => !settings.ether,
        "Церера" => !settings.ceres,
        _ => false,
    };
    off && JOKES.contains(&(source, text))
}

/// Раз в сутки, в разное время, что-нибудь слышно, даже если ничего не произошло.
/// Каждые третьи сутки – просто тишина: без неё шутки надоедят.
pub fn small_talk(time: Time) -> Option<(&'static str, &'static str)> {
    let day = time / DAY;
    // Час зависит от суток, чтобы записи не шли по расписанию.
    let hour = (day * 7 + 5) % 24;
    (time % DAY == hour * HOUR + 17 * 60).then(|| {
        if day % 3 == 0 {
            QUIET[(day / 3) as usize % QUIET.len()]
        } else {
            // Номер шутки по счёту. Шаг перемешивает источники и обходит весь список, это проверяет тест.
            let number = (day - day / 3 - 1) as usize;
            JOKES[number * JOKE_STEP % JOKES.len()]
        }
    })
}

const QUIET: [(&str, &str); 7] = [
    ("Радар", "Чисто"),
    ("Радар", "По-прежнему чисто"),
    ("Радар", "Чисто"),
    ("Радар", "Чисто. Даже слишком"),
    ("Телескоп", "Звёзды на месте, все пересчитаны"),
    ("Радар", "Ничего. Очень много ничего"),
    ("Радар", "Пусто. Как и обещали"),
];

const JOKE_STEP: usize = 11;

// Шутка не должна быть похожа на настоящую неполадку: игрок пойдёт её искать.
const JOKES: [(&str, &str); 102] = [
    ("Церера", "Для старателей проводится вебинар о выгорании. Начало через три недели"),
    ("Церера", "Вебинар о выгорании переносится: выгорел ведущий"),
    ("Церера", "Ваше мнение важно для нас. Оно поставлено в очередь"),
    ("Церера", "Напоминаем: валенки на пульте не хранить"),
    ("Церера", "Опрос об удовлетворённости перелётами продлён: никто не долетел"),
    ("Церера", "Ваш отпуск одобрен. Дорога в обе стороны – за счёт отпуска"),
    ("Церера", "Просим не писать в графе «причина задержки» слово «космос»"),
    ("Церера", "Утерян гаечный ключ, скорость два километра в секунду. Нашедших просим уклониться"),
    ("Церера", "Страховка покрывает всё, кроме космоса"),
    ("Церера", "День открытых дверей отменён по техническим причинам"),
    ("Церера", "Лифт на поверхность не работает. Прыгайте, тут невысоко"),
    ("Церера", "Учебная тревога прошла успешно. Просим вернуть шлюпку"),
    ("Церера", "Лекция «Есть ли жизнь на Церере» отменена: никто не пришёл"),
    ("Церера", "Поздравляем старателя месяца! Просим его выйти на связь"),
    ("Церера", "В бюро находок скафандр, левый валенок и спутник. Владельцев просим описать спутник"),
    ("Церера", "С понедельника вводится понедельник. Для тех, кто не на Земле, – тоже"),
    ("Эфир", "– Как там снаружи? – Снаружи"),
    ("Эфир", "– Ты где? – В космосе. – А точнее? – Точно в космосе"),
    ("Эфир", "– Меня слышно? – Нет. – Спасибо"),
    ("Эфир", "– У тебя где верх? – Где ботинки, там низ. Остальное верх"),
    ("Эфир", "– Закурить не найдётся? – Выйдем"),
    ("Эфир", "– Чего не спишь? – Заката жду. – Давно? – Четвёртый год"),
    ("Эфир", "– Помощь нужна? – Срочно! – Понял, вылетаю. Буду через неделю"),
    ("Эфир", "– Видел сегодня человека. – Где? – Иллюминатор протёр, а он там отражается"),
    ("Эфир", "– Космос большой? – Кому как. Мне в плечах жмёт"),
    ("Эфир", "– Чего ты боишься? – Тишины. – А ещё? – Когда в ней постучат"),
    ("Эфир", "– Далеко ещё? – Полпути. – Ты это месяц назад говорил. – Так смотря до чего"),
    ("Эфир", "– Что видно? – Всё. – И как? – Ничего"),
    ("Эфир", "Продам скафандр. Почти новый, один раз не подошёл"),
    ("Эфир", "Меняю вид на Млечный Путь на окно во двор"),
    ("Эфир", "Ищу попутчика до Весты. Разговорчивых просят лететь следом"),
    ("Эфир", "Примета: если после ремонта осталась гайка, значит, её положили с запасом"),
    ("Эфир", "Примета: свистеть в модуле – к деньгам. Если свистит сам модуль – к расходам"),
    ("Эфир", "Старательская мудрость: в космосе не бывает плохой погоды, бывает плохой скафандр"),
    ("Эфир", "Старательская мудрость: тормозить надо заранее, а жалеть можно и потом"),
    ("Радар", "Метеорит. Передумал"),
    ("Радар", "Пылинка. Прошла мимо"),
    ("Радар", "Вижу гаечный ключ. Уклонился он"),
    ("Радар", "Пролетела перчатка. Помахала"),
    ("Телескоп", "Свет этой звезды шёл к нам четыреста лет и попал в крышку объектива"),
    ("Телескоп", "На объектив что-то село. Уже улетело"),
    ("Телескоп", "Земля видна. Вас с неё – нет"),
    ("Телескоп", "Сатурн на месте. Кольца тоже, никто не позарился"),
    ("Телескоп", "Нашёл чёрную дыру. Нет, это крышка"),
    ("Модуль", "До ближайшего соседа всё ещё неделя"),
    ("Модуль", "Чай остыл"),
    ("Модуль", "За бортом минус сто. Форточку не открывать"),
    ("Церера", "Отдел вечности закрыт на обед. Обед тоже вечный"),
    ("Церера", "Понедельник переносится на субботу. Субботу не спросили"),
    ("Церера", "Принят младший научный сотрудник. Старший ушёл в себя, вернётся к четвергу"),
    ("Церера", "Институт вакуума отчитался: за квартал получено ничего, план перевыполнен"),
    ("Церера", "Диван из приёмной просим вернуть. Он числится как прибор"),
    ("Церера", "Справка о том, что справка не нужна, выдаётся по предъявлении справки"),
    ("Церера", "Премию за вечный двигатель решено выплачивать вечно, по копейке"),
    ("Церера", "Комиссия по необъяснимым явлениям не явилась. Объяснений нет"),
    ("Церера", "Найдено три лишних сотрудника. Один из них проводил инвентаризацию"),
    ("Церера", "Лаборатория времени сдала отчёт вчера. Задание ей дадут завтра"),
    ("Церера", "Конкурс на лучшее название конкурса продлён"),
    ("Церера", "Кот из второго отдела начал рассказывать сказку и забыл, чем кончилось"),
    ("Церера", "Открыта новая частица. Уходя, просим закрыть"),
    ("Церера", "Семинар о пользе лени не состоялся. Организаторы считают это успехом"),
    ("Церера", "Заявления на отпуск в прошлом принимаются до позапрошлой пятницы"),
    ("Церера", "Ответственный за случайности назначен случайно"),
    ("Церера", "Анкета: бывали ли вы в космосе? Если да, то с какой целью?"),
    ("Церера", "Бесконечность временно закрыта на переучёт"),
    ("Церера", "Бланки формы 8 кончились. Заявку на бланки подавайте на бланке формы 8"),
    ("Эфир", "Встретил себя из пятницы. Занял у него гаечный ключ, в пятницу отдам"),
    ("Эфир", "Попал в петлю времени. Зато выспался: три раза подряд в один вторник"),
    ("Эфир", "– Сепульки есть? – А вам для чего? – Просто спросил. – Просто не бывает"),
    ("Эфир", "Был на планете, где все вежливые. Еле улетел: провожали четыре года"),
    ("Эфир", "Открыл планету, назвал в честь тёти. Тётя обиделась: маленькая"),
    ("Эфир", "Планета оказалась разумной. Увидела меня и притворилась глупой"),
    ("Эфир", "Местные приняли меня за бога. Потом увидели, как я паркуюсь"),
    ("Эфир", "Съел ужин, который собирался съесть завтра. Завтра буду в недоумении"),
    ("Эфир", "Меня обвинили в том, что я ещё не прилетел. Пришлось лететь, подтверждать"),
    ("Эфир", "Роботы на той планете считают, что человека придумали. Я не стал спорить"),
    ("Эфир", "Три дня вёл переговоры с цивилизацией. Оказалось, плесень на обеде. Но умная"),
    ("Эфир", "Спросил дорогу у кометы. Она здесь тоже проездом"),
    ("Эфир", "Пишу мемуары. Половина ещё не случилась, но издатель торопит"),
    ("Эфир", "– Вы верите в инопланетян? – Нет. – А они в вас? – Просили не спрашивать"),
    ("Эфир", "– Это вход в чёрную дыру? – Вход. – А выход? – Пишите заявление"),
    ("Эфир", "– Который час? – Смотря где. – Здесь. – Здесь нет часов, здесь я"),
    ("Эфир", "– Ты человек? – По документам"),
    ("Эфир", "Меняю машину времени на такую же, но позавчера"),
    ("Эфир", "Продам звездолёт. Летала только бабушка: до булочной и на Сириус"),
    ("Эфир", "Старательская мудрость: если астероид ответил на стук, бурить невежливо"),
    ("Эфир", "Старательская мудрость: не знаешь, куда лететь, – лети медленнее"),
    ("Эфир", "Примета: встретить самого себя – к лишним вопросам"),
    ("Принтер", "Напечатал чертёж принтера. Горжусь"),
    ("Радар", "Метеорит поздоровался. Ответил по уставу"),
    ("Радар", "Пролетел чей-то понедельник"),
    ("Радар", "Обнаружена пустота. Сверил с каталогом: наша"),
    ("Телескоп", "Вселенная расширяется. На пульте свободнее не стало"),
    ("Телескоп", "Пересчитал звёзды. Одна лишняя, пусть будет"),
    ("Телескоп", "Рассмотрел Марс. Марс отвернулся"),
    ("Телескоп", "В туманности Андромеды горит свет. Кто-то тоже не спит"),
    ("Телескоп", "Видна комета. Хвост есть, пользы нет"),
    ("Модуль", "Суп в тюбике утверждает, что он борщ. Проверить нечем"),
    ("Модуль", "Тапочки найдены на потолке. Потолок – дело привычки"),
    ("Модуль", "Календарь просит уточнить, какой именно сегодня понедельник"),
    ("Модуль", "Кактус вырос на миллиметр. Событие занесено в журнал"),
    ("Модуль", "Паук в углу сплёл сеть. Пароль не говорит"),
];

/// От этого имени в канал пишут пираты.
pub const PIRATES: &str = "Пираты";

/// Что говорят пираты. Выбор зависит от времени мира, поэтому два нападения редко звучат одинаково.
fn threat(what: Threat, time: Time) -> &'static str {
    let lines = match what {
        Threat::Demand => [
            "Мы знаем, сколько у тебя кислорода. Готовь груз и не трогай пушки",
            "Не стреляй. Не зови соседей. Открой склад и жди",
            "Кричи, если хочешь. Тут вакуум. Груз – к люку",
            "Считай минуты. Мы пока посчитаем твой груз",
        ],
        Threat::Hurry => [
            "Соседям до тебя неделя. Нам – полчаса",
            "Мы тебя видим. Свет можешь не гасить",
            "Не спишь? Правильно. Потом выспишься",
            "Полчаса. Попрощайся со складом",
        ],
        Threat::Hurt => [
            "Это ты зря. Теперь мы злые",
            "Попал. Мы запомнили, откуда",
            "Поцарапал краску. Краска дороже тебя",
            "Мы хотели по-хорошему. Больше не хотим",
        ],
        Threat::Hatch => [
            "Тук-тук",
            "Открывай. Всё равно откроем",
            "Отойди от люка. Или не отходи",
            "Мы уже здесь. Чувствуешь, дует?",
        ],
        Threat::Flee => [
            "Живи пока. Мы тебя запомнили",
            "Космос маленький. Встретимся",
            "Болванки у тебя кончатся раньше, чем мы",
            "Спи спокойно. Если сможешь",
        ],
    };
    lines[time as usize % lines.len()]
}

/// Как система отговаривается, чтобы не стрелять по людям.
const EXCUSES: [&str; 3] = [
    "На корабле люди, по людям стрелять запрещено. Жду разрешения. Защита – B",
    "Попросил их отойти. Отказались. Стрелять всё равно нельзя",
    "Перечитал инструкцию. Стрелять нельзя. Про валенок на пульте ничего не сказано",
];

pub fn failure(why: Failure) -> String {
    let text = match why {
        Failure::Overloaded { excess } => {
            return format!(
                "С таким грузом горючего не хватит. Если выбросить {}, долечу. Пункт «Выбросить лишнее»",
                mass_up(excess)
            );
        }
        Failure::NoFuel => "Горючего не хватает, никуда не лечу",
        Failure::NothingToMine => "Здесь этого нет. Просто камень",
        Failure::NobodyHome => "Прилетел домой, а дома нет",
        Failure::NothingToLoad => "Грузить нечего",
        Failure::NoPart => "Нужной запчасти на складе нет",
        Failure::BrokenEngine => "Пробный пуск не удался, остаюсь на месте",
        Failure::BrokenPanels => "Ионному двигателю нужен ток, а панели сломаны. Остаюсь",
        Failure::TooSlowToFlee => "От пиратов на ионной тяге не уйти. За час сдвинемся на полкилометра",
        Failure::BrokenDrill => "Бур не работает, копать нечем",
        Failure::ShipNotFound => "Выручать некого: здесь никого нет",
        Failure::NeighbourGone => "Прилетел к соседу, а соседа нет. Груз при мне",
        Failure::RockNotFound => "Астероида нет ни здесь, ни рядом. Данные устарели",
    };
    text.into()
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
        Refusal::Vital => "Это горючее и воздух, их не выбрасывают",
        Refusal::NoRadio => "Связи нет: молчит передатчик или села батарея",
        Refusal::Dead => "Поздно",
        Refusal::Busy => "Принтер занят",
        Refusal::NoMaterials => "Не хватает железа, никеля или углеводородов",
        Refusal::NoPart => "Нужной запчасти рядом нет",
        Refusal::NotTogether => "Корабль слишком далеко",
        Refusal::NotOnCeres => "Для этого надо быть на Церере",
        Refusal::WrongFuel => "Вместе ставят только ионный и термоядерный: оба на воде",
        Refusal::NoWayBack => "Поздно: топлива на возврат уже не хватит",
        Refusal::NoRoom => "Не помещается, трюм полон",
        Refusal::Nothing => "Брать нечего",
        Refusal::AlreadyCalled => "Сосед уже летит, быстрее не сможет",
        Refusal::NoAnswer => "Сосед не отвечает",
        Refusal::NoTrust => "Сосед не даст: сначала верните долг или выручите его",
        Refusal::NeighbourPoor => "Соседу самому мало, столько не даст",
        Refusal::NeighbourBusy => "Соседу не на чем везти: комбайн в рейсе или без горючего",
        Refusal::NoTarget => "Стрелять не в кого",
        Refusal::OutOfRange => "Отсюда не достать",
        Refusal::NotReady => "Оружие ещё не готово",
        Refusal::NoSlugs => "Болванки кончились",
        Refusal::NoIron => "Железа не хватает",
        Refusal::NoPower => "Заряда не хватает",
        Refusal::NotInTrouble => "Вы не в беде: воздух есть, никто не застрял",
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

pub fn phrase(view: &View, time: Time, news: &News) -> (String, String, Tone) {
    // Корабль, который прислал новость, в ту же секунду могли и угнать.
    let from = |id: ShipId| view.ship(id).map_or("Комбайн", |one| ship(one)).to_string();
    let drive = |id: ShipId| view.ship(id).map_or(Drive::Methane, |one| one.drive);
    let is_module = |id: ShipId| id == view.module().id;
    let module = || "Модуль".to_string();
    let telescope = || "Телескоп".to_string();
    let ceres = || "Церера".to_string();
    let radar = || "Радар".to_string();
    let guns = || "Пушки".to_string();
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
        News::Refueled { ship, mass: water, paid: 0 } if drive(*ship).burns_water() => {
            (from(*ship), format!("Залил {} воды", mass(*water)), Calm)
        }
        News::Refueled { ship, mass: fuel, paid: 0 } => {
            let oxygen = view.breath_days;
            let text = format!("Взял {} горючего. Дышать вам осталось {}", mass(*fuel), days(oxygen));
            (from(*ship), text, if oxygen < 30 { Bad } else { Calm })
        }
        News::Refueled { ship, mass: fuel, paid } => {
            (from(*ship), format!("Заправил {} за {}", mass(*fuel), money(*paid)), Calm)
        }
        News::Drained { ship, mass: fuel } => {
            (from(*ship), format!("Слил на склад {} {}", mass(*fuel), fuel_of(drive(*ship))), Calm)
        }
        News::LowReturnFuel { ship } => {
            let what = fuel_of(drive(*ship));
            (from(*ship), format!("На обратный путь {what} не хватит. Просто чтобы вы знали"), Bad)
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
        News::Sold { good, mass, money: paid, held, .. } => {
            let mut text = format!("Приняли {}, вам {}", amount(*good, *mass), money(*paid));
            if *held > 0 {
                text += &format!(", ещё {} в счёт долга", money(*held));
            }
            (ceres(), text, Good)
        }
        News::HelpComing { arrive, on_credit } => {
            let bill = if *on_credit {
                "Помощь записали в долг"
            } else {
                "Помощь оплачена"
            };
            let wait = duration(arrive - time);
            (ceres(), format!("Сигнал приняли. Сосед уже вылетел, будет через {wait}. {bill}"), Good)
        }
        News::HelpCame => {
            let text = "Я же говорил, через неделю. Кислород выгрузил. Заходите и вы, если что";
            ("Сосед".into(), text.into(), Good)
        }
        News::HelpRefueled { ship, mass: fuel } => (
            "Сосед".into(),
            format!("{} заправил, дал {} {}", from(*ship), mass(*fuel), fuel_of(drive(*ship))),
            Good,
        ),
        News::Dumped { ship, cargo } => {
            let list: Vec<String> = cargo.iter().map(|(good, mass)| amount(good, mass)).collect();
            (from(*ship), format!("За бортом {}", list.join(", ")), Calm)
        }
        News::Done { ship } if is_module(*ship) => (module(), "Приехали".into(), Calm),
        News::Done { ship } => (from(*ship), "Приказ выполнен, жду следующего".into(), Calm),
        News::CycleDone { ship } => (from(*ship), "Круг закончен, начинаю новый".into(), Calm),
        News::Failed { ship, why: Failure::NoFuel } if drive(*ship).burns_water() => {
            (from(*ship), "Воды не хватает, никуда не лечу".into(), Bad)
        }
        News::Failed { ship, why: Failure::NoFuel } if is_module(*ship) => {
            let report = &view.module().report;
            let text = match ballast_to_throw(Drive::Methane, &report.hold, report.parts.mass()) {
                Some(excess) => format!(
                    "Горючего не хватает, склад слишком тяжёлый. Если выбросить {}, полетим. M, «Выбросить со склада»",
                    mass_up(excess)
                ),
                None => failure(Failure::NoFuel),
            };
            (module(), text, Bad)
        }
        News::Failed { ship, why } => (from(*ship), failure(*why), Bad),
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
                Purchase::IonHarvester => {
                    format!(
                        "Новый комбайн с ионным двигателем вылетел к вам, {}. Не торопите его",
                        money(*paid)
                    )
                }
            };
            let tail = if matches!(what, Purchase::Harvester | Purchase::IonHarvester) {
                ""
            } else {
                ". Груз ждёт на складе"
            };
            (ceres(), text + tail, Calm)
        }
        News::Refitted { ship, drive, paid, refund } => {
            let name = if is_module(*ship) { "Модуль".into() } else { from(*ship) };
            let back = if *refund > 0 {
                format!(". За слитое из баков вернули {}", money(*refund))
            } else {
                String::new()
            };
            let joke = if *drive == Drive::Fusion { ". Пенсия подождёт" } else { "" };
            let text = format!("{name}: двигатель теперь {}, {}{back}{joke}", engine(*drive), money(*paid));
            (ceres(), text, Good)
        }
        News::EngineAdded { ship, drive, paid } => {
            let name = from(*ship);
            let text = format!("{name}: поставили второй двигатель, {}, {}", engine(*drive), money(*paid));
            (ceres(), text, Good)
        }
        News::Upgraded { ship, what, paid } => {
            let text = format!("{}: поставили {}, {}", from(*ship), upgrade(*what), money(*paid));
            (ceres(), text, Good)
        }
        News::Transferred { from: giver, to, cargo } => {
            let text = match is_module(*to) {
                true => format!("Отдал на склад {}", picked(cargo)),
                false => format!("Перегрузил {}: {}", to_whom(view, *to), picked(cargo)),
            };
            (from(*giver), text, Calm)
        }
        News::TurnedBack { ship, to, arrive } => {
            let to = toward(view, *to, is_module(*ship));
            (from(*ship), format!("Поворачиваю обратно {to}, буду через {}", duration(arrive - time)), Calm)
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
        News::BodySeen { body } => {
            (telescope(), format!("{}. {}", planets::name(*body), planets::remark(*body, time)), Calm)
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
        News::PirateNotice => {
            let text = "В районе видели корабли без позывных. Оружие, напоминаем, запрещено. Держите болванки сухими. Защита – B";
            (ceres(), text.into(), Bad)
        }
        News::ColdRock { arrive } => {
            let text = format!(
                "Холодный камень, которого нет в каталоге. Летит к нам, будет через {}",
                duration(arrive - time)
            );
            (telescope(), text, Bad)
        }
        News::StrangerSeen { arrive } => {
            let text = format!(
                "Возможно, метеорит. Идёт прямо на нас, позывных нет. Будет через {}. Защита – B",
                duration(arrive - time)
            );
            (radar(), text, Deadly)
        }
        News::StrangerBrakes { arrive } => {
            let text = format!(
                "Тормозит. Метеориты не тормозят. Это пираты! Будут через {}",
                duration(arrive - time)
            );
            (radar(), text, Deadly)
        }
        News::Threat(what) => (PIRATES.into(), threat(*what, time).into(), Deadly),
        News::HoldingFire { step } => (guns(), EXCUSES.get(*step).copied().unwrap_or(EXCUSES[0]).into(), Bad),
        News::GaveUp => {
            let text = "Держался сколько мог. Ой. На пульт упал валенок, код 114";
            (guns(), text.into(), Bad)
        }
        News::TargetConfirmed => {
            (guns(), "Разрешение получено. Спасибо, самому мне нельзя. Целюсь как следует".into(), Good)
        }
        News::Lasers { shots, hits } => {
            let text = match (shots, hits) {
                (1, 0) => "Лазер: мимо".into(),
                (1, _) => "Лазер: попал, краска дымится".into(),
                _ => format!("Лазеры: попаданий {hits} из {shots}"),
            };
            (guns(), text, if *hits > 0 { Good } else { Calm })
        }
        News::Slug { hit: true } => (guns(), "Болванка попала".into(), Good),
        News::Slug { hit: false } => (guns(), "Болванка ушла мимо. Жалко болванку".into(), Calm),
        News::HitOurselves { node: what } => {
            (guns(), format!("Задели и себя. Сломано: {}", node(*what)), Bad)
        }
        News::TheyHit { node: what } => (module(), format!("В нас попали. Сломано: {}", node(*what)), Deadly),
        News::RaidFled => (radar(), "Пираты передумали и улетают".into(), Good),
        News::RaidOutrun => (radar(), "Погоня отстала: тормозить ей уже не за кем".into(), Good),
        News::Boarding { until } => {
            let text = format!("Стучат. Режут люк, хватит его на {}", duration(until - time));
            (module(), text, Deadly)
        }
        News::Yielded { cargo } if cargo.total() < Mass::kg(1) => {
            (PIRATES.into(), "Посмотрели ваш склад. Держитесь там. Улетаем".into(), Deadly)
        }
        News::Yielded { cargo } => {
            let text = format!("Приятно иметь дело. Взяли {}", list_of(cargo));
            (PIRATES.into(), text, Deadly)
        }
        News::Plundered { cargo } if cargo.total() < Mass::kg(1) => {
            (module(), "Вошли, осмотрелись и ушли: брать нечего".into(), Bad)
        }
        News::Plundered { cargo } => (module(), format!("Вас ограбили. Унесли {}", list_of(cargo)), Deadly),
        News::LootDropped { cargo } => {
            (radar(), format!("Пираты бросили груз: {}. Подобрали", list_of(cargo)), Good)
        }
        News::Captured { money: paid } => {
            let text = format!(
                "Они сдаются. Церера забрала корабль за {}. Рассказывать об этом не стоит",
                money(*paid)
            );
            (radar(), text, Good)
        }
        News::Killed => (module(), "Люк открыт. Это не соседи".into(), Deadly),
        News::Cast { slugs } => ("Принтер".into(), format!("Отлил болванок: {slugs}"), Good),
        News::Ambushed { ship } => {
            let text = "Рядом кто-то тормозит, позывных нет. Будут через час. Могу улететь, если прикажете";
            (from(*ship), text.into(), Deadly)
        }
        News::AmbushEscaped { ship } => (from(*ship), "Ушёл. Они остались с камнем".into(), Good),
        News::AmbushRepelled { ship } => (from(*ship), "Хотели меня угнать. Я не захотел".into(), Good),
        News::Robbed { ship, cargo } if cargo.total() < Mass::kg(1) => {
            (from(*ship), "Обыскали трюм, ничего не нашли, обозвали. Работаю дальше".into(), Bad)
        }
        News::Robbed { ship, cargo } => {
            (from(*ship), format!("Меня ограбили. Унесли {}. Цел", list_of(cargo)), Bad)
        }
        News::Stolen { name } => (name.clone(), "Меня угоняют. Было приятно с вами рабо".into(), Deadly),
        News::City(one) => {
            let (text, tone) = city::phrase(one, time);
            (ceres(), text, tone)
        }
        News::Neighbour { who, what } => {
            let persona = view.neighbour(*who).map_or(0, |one| one.persona);
            neighbours::phrase(persona, what, time)
        }
        News::AidGiven { ship, to, aid, mass } => {
            let name = view.neighbour(*to).map_or("Сосед", |one| neighbours::persona(one.persona).name);
            (
                from(*ship),
                format!("Отдал: {}. Получает {name}. Лечу домой", neighbours::aid(*aid, *mass)),
                Good,
            )
        }
        News::Surveyed { found: 0 } => (telescope(), "Обзор закончен, ничего нового".into(), Calm),
        News::Surveyed { found } => (telescope(), format!("Обзор закончен, новых камней: {found}"), Good),
    }
}

fn to_whom(view: &View, id: ShipId) -> String {
    view.ship(id).map_or("кому-то".into(), |one| format!("на {}", ship(one)))
}

fn list_of(cargo: &Stock) -> String {
    cargo.iter().map(|(good, mass)| amount(good, mass)).collect::<Vec<_>>().join(", ")
}

/// «1 сутки», «60 суток».
pub fn days(count: i64) -> String {
    if count % 10 == 1 && count % 100 != 11 {
        format!("{count} сутки")
    } else {
        format!("{count} суток")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Всё, что слышно за столько суток. В сутки – ровно одна запись.
    fn heard(days: i64) -> Vec<(&'static str, &'static str)> {
        (0..days)
            .map(|day| {
                let mut lines = (0..DAY / 60).filter_map(|minute| small_talk(day * DAY + minute * 60));
                let line = lines.next().expect("каждый день что-нибудь слышно");
                assert_eq!(lines.next(), None);
                line
            })
            .collect()
    }

    #[test]
    fn every_joke_is_told_once_before_any_repeats() {
        let cycle = 3 * JOKES.len() as i64 / 2 + 1;
        let told: Vec<_> = heard(cycle).into_iter().filter(|line| JOKES.contains(line)).collect();
        let different: BTreeSet<_> = told.iter().collect();
        assert_eq!((told.len(), different.len()), (JOKES.len(), JOKES.len()));
    }

    #[test]
    fn every_third_day_is_quiet() {
        for (day, line) in heard(60).into_iter().enumerate() {
            assert_eq!(QUIET.contains(&line), day % 3 == 0, "{day}: {line:?}");
        }
    }

    #[test]
    fn chatter_can_be_hidden_but_business_stays() {
        let mut journal = Journal::default();
        for (source, text) in JOKES {
            journal.write(0, source, text, Tone::Calm);
        }
        journal.write(0, "Церера", "Приняли 5 т железа, вам 12 500 кр", Tone::Good);
        let count = |settings| journal.visible(&settings).len();
        let from = |name| JOKES.iter().filter(|(source, _)| *source == name).count();
        assert_eq!(count(Settings::default()), JOKES.len() + 1 - from("Эфир") - from("Церера"));
        let all = Settings { ether: true, ceres: true, ..Settings::default() };
        assert_eq!(count(all), JOKES.len() + 1);
        assert_eq!(count(Settings { ether: false, ..all }), JOKES.len() + 1 - from("Эфир"));
        let quiet = Settings { ceres: false, ..all };
        assert_eq!(count(quiet), JOKES.len() + 1 - from("Церера"));
        assert!(journal.visible(&quiet).last().unwrap().text.contains("Приняли"));
    }

    #[test]
    fn good_news_has_its_own_switch_but_a_promo_is_business() {
        let mut journal = Journal::default();
        let game = crate::game::Game::new(812);
        let promo = world::Promo { good: world::Good::Iron, percent: 30, until: DAY };
        for news in [CityNews::Built { number: 0 }, CityNews::Promo(promo)] {
            journal.news(&game.view(), 0, &News::City(news));
        }
        assert_eq!(journal.visible(&Settings::default()).len(), 2);
        let quiet = Settings { good_news: false, ..Settings::default() };
        let left = journal.visible(&quiet);
        assert!(left.len() == 1 && left[0].text.starts_with("Акция"), "{left:?}");
    }

    #[test]
    fn pirates_do_not_repeat_themselves() {
        for what in [Threat::Demand, Threat::Hurry, Threat::Hurt, Threat::Hatch, Threat::Flee] {
            let said: BTreeSet<_> = (0..4).map(|time| threat(what, time)).collect();
            assert_eq!(said.len(), 4, "{what:?}");
            assert!(said.iter().all(|text| text.chars().count() <= 90));
        }
        assert_eq!(EXCUSES.len(), world::balance::HOLD_FIRE.len());
    }

    #[test]
    fn jokes_are_short() {
        // Не больше трёх строк в самом узком журнале.
        for (_, text) in JOKES {
            assert!(text.chars().count() <= 90, "{text}");
        }
    }
}
