//! Меню: что можно приказать. Меню пересобирается из свежих данных каждый кадр, хранится только выбор.

use ratatui::style::Color;
use world::balance::{
    CAST_IRON, CAST_SLUGS, CAST_TIME, DEBT_TIME, EXTRA_HOLD, EXTRA_HOLD_MASS, EXTRA_TANK, EXTRA_TANK_MASS,
    HARVESTER_HOLD, LASER_ENERGY, LASER_RANGE, PENSION, PRINT_COST, PRINT_TIME, SLUG_RANGE, SOS_BREATH_DAYS,
    SOS_COST, SOS_WAIT, SPECTRUM_RANGE, SURVEY_RANGE, engine_price, price, upgrade_price,
};
use world::{
    Aid, Body, Command, DAY, Debt, Defence, Depot, Destination, Good, Guard, Location, Look, Mass, Node,
    Order, Place, Point, Processor, ProspectorId, Purchase, RaidPhase, RaidView, RockId, RockKind, RockView,
    ShipId, ShipKind, ShipView, Upgrade, View, Warehouse, fuel_from_raw, fuel_per_day, propellant_in,
    raw_for_fuel,
};
use world::{BALLAST, Drive, after_processing, ballast_to_throw, fuel_cents, fuel_in, fuel_to_add};

use crate::format::*;
use crate::game::{Game, ME};
use crate::journal::days;
use crate::neighbours;
use crate::planets;
use crate::rock_picture;
use crate::settings::{Settings, Switch, Volume};

/// Какое меню открыто.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Ships,
    Ship(ShipId),
    MineRock(ShipId),
    MineGood(ShipId, RockId),
    MineAmount(ShipId, RockId, Good),
    MineDeliver(ShipId, RockId, Good, Mass),
    HaulGood(ShipId),
    HaulAmount(ShipId, Good),
    RescueWhom(ShipId),
    RescuePart(ShipId, ShipId),
    RescueFuel(ShipId, ShipId, Option<Node>),
    Fly(ShipId),
    FlyRock(ShipId),
    Refuel(ShipId),
    /// Слить топливо обратно на склад.
    Drain(ShipId),
    /// Что забрать с Цереры: корабль и то, что уже выбрано.
    Collect(ShipId, Warehouse),
    CollectAmount(ShipId, Warehouse, Good),
    /// Поставить другой двигатель. Только на Церере.
    Refit(ShipId),
    Repair(ShipId),
    Charge(ShipId),
    Confirm(ShipId, Order, bool),
    /// То же, но игрок уже выбрал, на каком из двух двигателей лететь.
    ConfirmOn(ShipId, Order, bool, Drive),
    /// Перегрузить на другой корабль рядом: кому, что и сколько.
    TransferTo(ShipId),
    Transfer(ShipId, ShipId),
    TransferAmount(ShipId, ShipId, Good),
    /// Дополнительный трюм и баки. Только на Церере.
    Upgrade(ShipId),
    Module,
    Print,
    Ceres,
    BuyGood(Good),
    SellGood,
    /// Купить готовое горючее на Церере.
    FuelUp,
    /// Выбросить со склада модуля: что и сколько.
    ThrowGood,
    ThrowAmount(Good),
    Sos,
    /// Соседи, один из них, сколько у него попросить и чем к нему лететь.
    Neighbours,
    Neighbour(ProspectorId),
    Borrow(ProspectorId, Aid),
    Deliver(ProspectorId, Aid, Mass),
    /// Пушки, дежурный приказ и бой.
    Defence,
    Telescope,
    LookAt(RockId),
    /// Церера и планеты.
    Bodies,
    Help,
    HelpAbout(usize),
    Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Open(Page),
    /// Заменить открытую страницу, например отметить в ней строку.
    Turn(Page),
    /// Закрыть страницу и заменить ту, что под ней.
    Return(Page),
    /// Выполнить и закрыть меню.
    Do(Command),
    /// Выполнить и остаться.
    Tweak(Command),
    /// Выполнить и вернуться на страницу назад.
    Apply(Command),
    /// Изменить настройку и остаться.
    Switch(Switch),
    /// Показать снимок астероида.
    Show(RockId),
    /// Сделать этого сейчас нельзя, но объяснить можно.
    Explain(String),
    Close,
}

pub struct Item {
    pub label: String,
    pub choice: Choice,
    /// С этого пункта начинается раздел.
    pub section: Option<Section>,
}

/// Заголовок раздела: прибор и что он сейчас делает. Выбрать его нельзя.
pub struct Section {
    pub title: &'static str,
    pub state: String,
    pub color: Color,
    /// Сколько сделано, %.
    pub done: Option<i64>,
    /// Строка под заголовком.
    pub note: Option<String>,
}

impl Section {
    fn new(title: &'static str, (state, color): (String, Color)) -> Section {
        Section { title, state, color, done: None, note: None }
    }
}

pub struct Menu {
    pub title: String,
    /// Пояснения над пунктами.
    pub text: Vec<String>,
    pub items: Vec<Item>,
    /// Корабль, вид которого нарисован рядом с пояснениями.
    pub ship: Option<ShipId>,
}

impl Menu {
    fn new(title: impl Into<String>) -> Menu {
        Menu { title: title.into(), text: Vec::new(), items: Vec::new(), ship: None }
    }

    fn say(&mut self, line: impl Into<String>) {
        self.text.push(line.into());
    }

    fn open(&mut self, label: impl Into<String>, page: Page) {
        self.add(label, Choice::Open(page));
    }

    fn add(&mut self, label: impl Into<String>, choice: Choice) {
        self.items.push(Item { label: label.into(), choice, section: None });
    }

    /// Начинает раздел с пункта, который добавлен последним.
    fn head(&mut self, section: Section) {
        if let Some(item) = self.items.last_mut() {
            item.section = Some(section);
        }
    }
}

/// Сколько груза предлагать, тонны.
const LOADS: [i64; 5] = [1, 2, 5, 10, 20];

/// Сколько груза предлагать этому комбайну: с дополнительным трюмом ещё и полный.
fn loads_for(view: &View, id: ShipId) -> Vec<Mass> {
    let full = capacity(view, id);
    let mut loads: Vec<Mass> = LOADS.map(Mass::tons).into();
    if !loads.contains(&full) {
        loads.push(full);
    }
    loads
}

fn capacity(view: &View, id: ShipId) -> Mass {
    view.ship(id).map_or(HARVESTER_HOLD, |one| one.upgrades.hold_capacity())
}

pub fn build(page: &Page, game: &Game, settings: &Settings) -> Menu {
    let view = &game.view();
    match page {
        Page::Ships => ships(view),
        Page::Ship(id) => with_ship(view, *id, |ship| ship_page(game, view, ship)),
        Page::MineRock(ship) => {
            let mut menu = Menu::new("Где добывать");
            menu.say(ROCK_LIST);
            for rock in rocks_by_distance(view) {
                menu.open(rock_line(view, rock), Page::MineGood(*ship, rock.chart.rock));
            }
            menu
        }
        Page::MineGood(ship, id) => mine_good(view, *ship, *id),
        Page::MineAmount(ship, rock_id, what) => {
            let mut menu = Menu::new(format!("Сколько {} взять", genitive(*what)));
            let per_day = world::balance::drill_per_day(*what);
            menu.say(format!(
                "За сутки комбайн добывает {}, в трюм входит {}.",
                mass(per_day),
                mass(capacity(view, *ship))
            ));
            for load in loads_for(view, *ship) {
                let time = duration(load.times(per_day.per_second_of_day()));
                let label = format!("{:>5}   копать {time}", mass(load));
                menu.open(label, Page::MineDeliver(*ship, *rock_id, *what, load));
            }
            menu
        }
        Page::MineDeliver(ship, rock, good, amount) => {
            let mut menu = Menu::new("Куда везти");
            menu.say("Повторяющуюся задачу отменит любая неприятность.");
            for (label, deliver, repeat) in [
                ("Домой, один раз", Depot::Home, false),
                ("Домой, и так по кругу", Depot::Home, true),
                ("На Цереру и продать, один раз", Depot::Ceres, false),
                ("На Цереру и продать, и так по кругу", Depot::Ceres, true),
            ] {
                let order = Order::Mine { rock: *rock, good: *good, amount: *amount, deliver };
                menu.open(label, Page::Confirm(*ship, order, repeat));
            }
            menu
        }
        Page::HaulGood(ship) => {
            let mut menu = Menu::new("Что отвезти на Цереру");
            for (what, amount) in view.module().report.hold.iter() {
                let label = format!(
                    "{:<14} на складе {:>9}, цена {} за тонну",
                    good(what),
                    mass(amount),
                    money(view.sell_cents(what) * 10)
                );
                menu.open(label, Page::HaulAmount(*ship, what));
            }
            menu
        }
        Page::HaulAmount(ship, what) => {
            let mut menu = Menu::new(format!("Сколько {} отвезти", genitive(*what)));
            if *what == Good::Oxygen {
                menu.say("Этим кислородом вы дышите. Просто напоминаю.");
            }
            for load in loads_for(view, *ship) {
                let income = money(view.sell_cents(*what) * load.whole_kg() / 100);
                let order = Order::Haul { good: *what, amount: load };
                menu.open(format!("{:>5}   это {income}", mass(load)), Page::Confirm(*ship, order, false));
            }
            menu
        }
        Page::RescueWhom(ship) => {
            let mut menu = Menu::new("Кого выручать");
            menu.say("Летим туда, где корабль видели или слышали в последний раз.");
            for other in view.harvesters().filter(|other| other.id != *ship) {
                menu.open(ship_line(view, other), Page::RescuePart(*ship, other.id));
            }
            menu
        }
        Page::RescuePart(ship, target) => {
            let mut menu = Menu::new("Какую запчасть взять");
            if let Some(target) = view.ship(*target) {
                menu.say(match target.report.broken.as_slice() {
                    [] => "Что сломалось, неизвестно. Молчат обычно из-за передатчика или батареи.".into(),
                    broken => format!("Сломано: {}.", join(broken)),
                });
            }
            menu.open("Без запчасти: только зарядить и заправить", Page::RescueFuel(*ship, *target, None));
            for part in Node::ALL.into_iter().filter(|part| *part != Node::Processor) {
                let count = view.module().report.parts.count(part);
                if count > 0 {
                    let label = format!("{}, на складе {count}", node(part));
                    menu.open(label, Page::RescueFuel(*ship, *target, Some(part)));
                }
            }
            menu
        }
        Page::RescueFuel(ship, target, part) => {
            let drive = |id: &ShipId| view.ship(*id).map_or(Drive::Methane, |one| one.drive);
            let (own, his) = (drive(ship), drive(target));
            let mut menu = Menu::new(format!("Сколько {} ему отвезти", fuel_of(his)));
            let loads: &[i64] = if own.burns_water() != his.burns_water() {
                menu.say(
                    "Двигатели у них разные, поделиться топливом не получится. Починить и зарядить можно.",
                );
                &[0]
            } else if his.burns_water() {
                menu.say("Ионному на миллион километров хватит тонны, термоядерному с грузом – 7 т.");
                &[0, 1, 2, 7]
            } else {
                menu.say("Пустому комбайну на перелёт нужно около 6 т, с 20 т груза – около 20 т.");
                &[0, 6, 10, 20]
            };
            for tons in loads.iter().copied() {
                let order = Order::Rescue { ship: *target, part: *part, fuel: Mass::tons(tons) };
                let label = if tons == 0 { "Нисколько".into() } else { format!("{tons} т") };
                menu.open(label, Page::Confirm(*ship, order, false));
            }
            menu
        }
        Page::Fly(ship) => with_ship(view, *ship, |ship| fly_page(view, ship)),
        Page::FlyRock(ship) => {
            let mut menu = Menu::new("К какому астероиду лететь");
            menu.say(ROCK_LIST);
            for rock in rocks_by_distance(view) {
                let to = Destination::Rock(rock.chart.rock);
                menu.open(rock_line(view, rock), Page::Confirm(*ship, Order::Fly { to }, false));
            }
            menu
        }
        Page::Refuel(ship) => with_ship(view, *ship, |ship| refuel_page(view, ship)),
        Page::Drain(ship) => with_ship(view, *ship, drain_page),
        Page::Collect(ship, pick) => with_ship(view, *ship, |ship| collect_page(view, ship, pick)),
        Page::CollectAmount(ship, pick, what) => collect_amount(view, *ship, pick, *what),
        Page::Refit(ship) => with_ship(view, *ship, |ship| refit_page(view, ship)),
        Page::Repair(ship) => with_ship(view, *ship, |ship| repair_page(view, ship)),
        Page::Charge(from) => {
            let mut menu = Menu::new("Кому отдать половину заряда");
            let place = view.ship(*from).map(|ship| ship.report.location.clone());
            let near = |ship: &&ShipView| ship.id != *from && Some(&ship.report.location) == place.as_ref();
            for to in view.ships.iter().filter(near) {
                let label = format!("{}, заряд {}%", ship(to), charge_percent(to));
                menu.add(label, Choice::Do(Command::Charge { from: *from, to: to.id }));
            }
            menu
        }
        Page::Confirm(ship, order, repeat) => confirm(game, view, *ship, order, *repeat, None),
        Page::ConfirmOn(ship, order, repeat, drive) => {
            confirm(game, view, *ship, order, *repeat, Some(*drive))
        }
        Page::TransferTo(from) => with_ship(view, *from, |ship| transfer_to(view, ship)),
        Page::Transfer(from, to) => with_ship(view, *from, |ship| transfer_page(view, ship, *to)),
        Page::TransferAmount(from, to, what) => {
            with_ship(view, *from, |ship| transfer_amount(view, ship, *to, *what))
        }
        Page::Upgrade(ship) => with_ship(view, *ship, |ship| upgrade_page(view, ship)),
        Page::Module => module_page(game, view),
        Page::Print => {
            let mut menu = Menu::new("Что печатать");
            let cost: Vec<String> = PRINT_COST.iter().map(|(good, mass)| amount(*good, *mass)).collect();
            menu.say(format!("На одну запчасть уйдёт {} и четверо суток.", cost.join(", ")));
            for part in Node::ALL {
                let label =
                    format!("{:<18} на складе {}", node(part), view.module().report.parts.count(part));
                menu.add(label, Choice::Do(Command::Print(part)));
            }
            menu
        }
        Page::Ceres => ceres_page(view),
        Page::BuyGood(what) => {
            let mut menu = Menu::new(format!("Купить: {}", good(*what)));
            menu.say(format!("У вас {}.", money(view.money)));
            for load in LOADS.map(Mass::tons) {
                let purchase = Purchase::Good(*what, load);
                let label = format!("{:>5} за {}", mass(load), money(purchase.cost().unwrap_or(0)));
                menu.add(label, Choice::Do(Command::Buy(purchase)));
            }
            menu
        }
        Page::FuelUp => fuel_up(view),
        Page::ThrowGood => throw_good(view),
        Page::ThrowAmount(what) => throw_amount(view, *what),
        Page::SellGood => {
            let mut menu = Menu::new("Продать со склада модуля");
            for (what, all) in view.module().report.hold.iter() {
                for load in [Mass::tons(1), Mass::tons(10), all] {
                    if load > all || (load == all && what == Good::Oxygen) {
                        continue;
                    }
                    let income = money(view.sell_cents(what) * load.whole_kg() / 100);
                    let sell = Command::Sell { good: what, mass: load };
                    menu.add(format!("{} за {income}", amount(what, load)), Choice::Tweak(sell));
                }
            }
            menu
        }
        Page::Sos => sos_page(view),
        Page::Neighbours => neighbours_page(view),
        Page::Neighbour(id) => neighbour_page(view, *id),
        Page::Borrow(id, what) => borrow_page(view, *id, *what),
        Page::Deliver(id, what, mass) => deliver_page(view, *id, *what, *mass),
        Page::Defence => defence_page(view),
        Page::Telescope => telescope_page(view),
        Page::Bodies => bodies_page(view),
        Page::LookAt(id) => {
            let mut menu = Menu::new(rock(*id));
            if let Some(rock) = view.rock(*id) {
                for line in rock_details(view, rock) {
                    menu.say(line);
                }
                menu.add(
                    "Уточнить место (видимый диапазон, 2 ч)",
                    Choice::Do(Command::Observe(Look::Visible(*id))),
                );
                if rock.place.distance(view.module().place) <= SPECTRUM_RANGE {
                    let look = Command::Observe(Look::Spectrum(*id));
                    menu.add("Узнать состав (спектрометр, 8 ч)", Choice::Do(look));
                } else {
                    menu.say(format!(
                        "Для спектрометра далеко: нужно не больше {}.",
                        distance(SPECTRUM_RANGE)
                    ));
                }
                if rock_picture::is_known(rock) {
                    menu.add("Посмотреть снимок", Choice::Show(*id));
                }
            }
            menu
        }
        Page::Help => help(),
        Page::HelpAbout(topic) => help_about(*topic),
        Page::Settings => settings_page(settings),
    }
}

fn with_ship(view: &View, id: ShipId, page: impl Fn(&ShipView) -> Menu) -> Menu {
    view.ship(id).map_or_else(|| Menu::new("Корабль не найден"), page)
}

fn join(nodes: &[Node]) -> String {
    nodes.iter().map(|part| node(*part)).collect::<Vec<_>>().join(", ")
}

pub fn charge_percent(ship: &ShipView) -> i64 {
    let capacity = match ship.kind {
        ShipKind::Harvester => world::balance::HARVESTER_BATTERY,
        ShipKind::Module => world::balance::MODULE_BATTERY,
    };
    // С округлением вверх: почти севшая батарея – это ещё не ноль.
    (ship.report.battery * 100 + capacity - 1) / capacity
}

/// Возможная причина молчания. Наверняка старатель её не знает.
pub fn silence(view: &View, ship: &ShipView) -> &'static str {
    if !view.radio {
        // Не слышно никого: дело не в комбайне.
        "(нет связи)"
    } else if charge_percent(ship) <= 1 {
        "(батарея?)"
    } else {
        "(сломан?)"
    }
}

/// Чем корабль занят, насколько это известно.
pub fn doing(view: &View, ship: &ShipView) -> String {
    if !ship.in_touch {
        let ago = short_duration(view.time - ship.report.time);
        return format!("молчит {ago} {}", silence(view, ship));
    }
    let report = &ship.report;
    if report.battery == 0 {
        return "без заряда".into();
    }
    let module = ship.kind == ShipKind::Module;
    match &report.location {
        Location::Flying(leg) => {
            let left = short_duration(leg.arrive - view.time);
            format!("{}, {left}", toward(view, leg.bound, module))
        }
        Location::At(place) => match &report.task {
            Some(task) => match (&task.order, place) {
                (Order::Mine { rock: id, good: what, .. }, Place::Rock(here)) if id == here => {
                    format!("копает: {}", good(*what))
                }
                (_, Place::Void(_)) => "ищет астероид".into(),
                _ => at(view, *place, module),
            },
            None => at(view, *place, module),
        },
    }
}

fn ship_line(view: &View, one: &ShipView) -> String {
    let broken = if one.report.broken.is_empty() { "" } else { ", сломан" };
    format!("{:<8} {}{broken}", ship(one), doing(view, one))
}

fn ships(view: &View) -> Menu {
    let mut menu = Menu::new("Корабли");
    for one in &view.ships {
        menu.open(ship_line(view, one), Page::Ship(one.id));
    }
    menu
}

pub fn cargo(ship: &ShipView) -> String {
    let list: Vec<String> = ship.report.hold.iter().map(|(good, mass)| amount(good, mass)).collect();
    if list.is_empty() { "пусто".into() } else { list.join(", ") }
}

/// Приказ корабля целиком, если он есть.
pub fn task(ship: &ShipView) -> Option<String> {
    let task = ship.report.task.as_ref()?;
    Some(format!("{}{}", describe(&task.order), if task.repeat { ", по кругу" } else { "" }))
}

fn describe(order: &Order) -> String {
    match order {
        Order::Fly { to } => match to {
            Destination::Home => "лететь домой".into(),
            Destination::Ceres => "лететь на Цереру".into(),
            Destination::Rock(id) => format!("лететь к {}", rock(*id)),
            Destination::Ship(_) => "лететь к застрявшему".into(),
            Destination::Point(_) => "лететь в пустоту".into(),
            Destination::Prospector(_) => "лететь к соседу".into(),
        },
        Order::Mine { rock: id, good: what, amount: load, deliver } => {
            let to = if *deliver == Depot::Home { "домой" } else { "на Цереру" };
            format!("добыть {} у {} и отвезти {to}", amount(*what, *load), rock(*id))
        }
        Order::Haul { good: what, amount: load } => format!("отвезти на Цереру {}", amount(*what, *load)),
        Order::Collect => "забрать заказ с Цереры".into(),
        Order::CollectSome(pick) => format!("забрать с Цереры {}", picked(pick)),
        Order::Rescue { .. } => "выручить застрявшего".into(),
        Order::Deliver { aid: what, mass, .. } => {
            format!("отвезти соседу {} и вернуться", neighbours::aid(*what, *mass))
        }
    }
}

/// Корабли, которые стоят в том же месте.
fn beside<'a>(view: &'a View, one: &ShipView) -> Vec<&'a ShipView> {
    let here = &one.report.location;
    let near = |other: &&ShipView| {
        other.id != one.id && matches!(here, Location::At(_)) && other.report.location == *here
    };
    view.ships.iter().filter(near).collect()
}

/// Предложение вернуться, пока это ещё возможно.
fn offer_return(menu: &mut Menu, game: &Game, view: &View, one: &ShipView) {
    if let Some(back) = game.world.turn_back(ME, one.id) {
        let label = format!("Вернуться назад (передумать можно {})", duration(back.until - view.time));
        menu.add(label, Choice::Do(Command::TurnBack { ship: one.id }));
        menu.say(format!(
            "Если повернуть сейчас, вернётся через {} и сожжёт {} {}. Приказ отменится.",
            duration(back.arrive - view.time),
            mass(back.fuel),
            fuel_of(one.drive)
        ));
    }
}

fn offer_transfer(menu: &mut Menu, view: &View, one: &ShipView) {
    let has = !one.report.hold.is_empty() || one.report.parts.total() > 0;
    match beside(view, one).as_slice() {
        _ if !has || !one.in_touch => {}
        [] => {}
        [only] => menu.open(format!("Перегрузить на {}…", to_ship(only)), Page::Transfer(one.id, only.id)),
        _ => menu.open("Перегрузить на другой корабль…", Page::TransferTo(one.id)),
    }
}

/// На что перегружать: «модуль», «YOLO812».
fn to_ship(one: &ShipView) -> &str {
    if one.kind == ShipKind::Module { "модуль" } else { ship(one) }
}

fn transfer_to(view: &View, one: &ShipView) -> Menu {
    let mut menu = Menu::new("На какой корабль перегрузить");
    for other in beside(view, one) {
        menu.open(ship_line(view, other), Page::Transfer(one.id, other.id));
    }
    menu
}

fn transfer_page(view: &View, one: &ShipView, to: ShipId) -> Menu {
    let Some(other) = view.ship(to) else { return Menu::new("Корабль не найден") };
    let mut menu = Menu::new(format!("{} → {}", ship(one), ship(other)));
    if let Some(room) = room(other) {
        menu.say(format!("В трюм {} войдёт ещё {}.", ship(other), mass(room)));
    }
    if one.kind == ShipKind::Module {
        menu.say(
            "С запчастями на борту комбайн может слетать к другому, а чинить прикажете оттуда же, из меню.",
        );
    }
    for (what, all) in one.report.hold.iter().filter(|(_, mass)| *mass >= Mass::kg(1)) {
        let label = format!("{:<20}{:>9}", capitalize(good(what)), mass(all));
        menu.open(label, Page::TransferAmount(one.id, to, what));
    }
    for part in Node::ALL {
        let count = one.report.parts.count(part);
        if count > 0 {
            let label = format!("{:<20}{count:>9}", format!("Запчасть: {}", node(part)));
            menu.add(label, Choice::Tweak(Command::TransferPart { from: one.id, to, node: part }));
        }
    }
    if menu.items.is_empty() {
        menu.say("Больше перегружать нечего.");
    }
    menu
}

/// Сколько ещё войдёт в трюм. У модуля склад не ограничен.
fn room(one: &ShipView) -> Option<Mass> {
    let taken = one.report.hold.total() + one.report.parts.mass();
    (one.kind == ShipKind::Harvester).then(|| (one.upgrades.hold_capacity() - taken).or_zero())
}

fn transfer_amount(view: &View, one: &ShipView, to: ShipId, what: Good) -> Menu {
    let mut menu = Menu::new(format!("Сколько {} перегрузить", genitive(what)));
    let all = one.report.hold[what];
    let most = view.ship(to).and_then(room).map_or(all, |room| all.min(room));
    menu.say(format!("Есть {}, поместится {}.", mass(all), mass(most)));
    if what == Good::Oxygen && one.kind == ShipKind::Module {
        menu.say("Этим кислородом вы дышите. Просто напоминаю.");
    }
    let mut add = |label: String, load: Mass| {
        let give = Command::Transfer { from: one.id, to, good: what, mass: load };
        menu.add(label, Choice::Apply(give));
    };
    // Весь кислород со склада одним нажатием не отдают.
    if !(what == Good::Oxygen && one.kind == ShipKind::Module) {
        add(format!("Всё, что поместится, {}", mass(most)), most);
    }
    for load in [Mass::kg(100)].into_iter().chain(LOADS.map(Mass::tons)).filter(|load| *load < most) {
        add(mass(load), load);
    }
    menu
}

fn upgrade_page(view: &View, one: &ShipView) -> Menu {
    let mut menu = Menu::new(format!("Дополнить {}", ship(one)));
    menu.say(format!("У вас {}. Каждое ставят один раз.", money(view.money)));
    menu.say("С полным большим трюмом издалека в обычные баки горючего не влезет: к трюму нужны и баки.");
    for (what, more, own) in
        [(Upgrade::Hold, EXTRA_HOLD, EXTRA_HOLD_MASS), (Upgrade::Tank, EXTRA_TANK, EXTRA_TANK_MASS)]
    {
        let name = capitalize(upgrade(what));
        if one.upgrades.has(what) {
            menu.add(format!("{name}: уже стоит"), Choice::Explain("Второй такой не поставить".into()));
        } else {
            let cost = money(upgrade_price(what));
            let label = format!("{name}: +{}, весит {}, {cost}", mass(more), mass(own));
            menu.add(label, Choice::Tweak(Command::Upgrade { ship: one.id, what }));
        }
    }
    menu
}

fn ship_page(game: &Game, view: &View, one: &ShipView) -> Menu {
    let mut menu = Menu { ship: Some(one.id), ..Menu::new(ship(one)) };
    let report = &one.report;
    if !one.in_touch {
        let ago = duration(view.time - report.time);
        menu.say(format!("На связь не выходит {ago}. Ниже то, что было известно тогда."));
    }
    let mut now = doing(view, one);
    if one.in_touch
        && let Some(task) = task(one)
    {
        now = format!("{now}. Приказ: {task}");
    }
    menu.say(format!("Сейчас: {now}."));
    menu.say(format!(
        "Заряд {}%, до Цереры {}.",
        charge_percent(one),
        distance(one.place.distance(Point::CERES))
    ));
    if !report.broken.is_empty() {
        menu.say(format!("Сломано: {}.", join(&report.broken)));
    }
    let id = one.id;
    if one.kind == ShipKind::Harvester {
        let fuel = capitalize(fuel_of(one.drive));
        menu.say(format!(
            "{fuel} в баках {}, в трюме {}. {}.",
            mass(report.propellant),
            cargo(one),
            engines(one)
        ));
        offer_return(&mut menu, game, view, one);
        menu.open("Добывать…", Page::MineRock(id));
        menu.open("Отвезти со склада на Цереру…", Page::HaulGood(id));
        menu.open("Забрать заказ с Цереры…", Page::Collect(id, Warehouse::default()));
        menu.open("Выручить другой комбайн…", Page::RescueWhom(id));
    }
    menu.open("Лететь…", Page::Fly(id));
    if one.kind == ShipKind::Harvester {
        menu.open("Заправить…", Page::Refuel(id));
    }
    if one.kind == ShipKind::Harvester && one.home && report.propellant >= Mass::kg(1) {
        let what = if one.drive.burns_water() { "воду" } else { "горючее" };
        menu.open(format!("Слить {what} на склад…"), Page::Drain(id));
    }
    if one.in_touch && report.location == Location::At(Place::Ceres) {
        menu.open("Двигатели…", Page::Refit(id));
        if one.kind == ShipKind::Harvester {
            menu.open("Дополнительный трюм и баки…", Page::Upgrade(id));
        }
    }
    offer_transfer(&mut menu, view, one);
    if one.kind == ShipKind::Harvester && one.home && !report.hold.is_empty() {
        menu.add("Выгрузить на склад", Choice::Do(Command::Unload { ship: id }));
    }
    menu.open("Починить…", Page::Repair(id));
    menu.open("Поделиться зарядом…", Page::Charge(id));
    if report.task.is_some() {
        menu.add("Отменить приказ", Choice::Do(Command::Cancel { ship: id }));
    }
    if one.stranded && !one.home {
        menu.say("Сам он отсюда не улетит, даже пустым. Выручит другой комбайн, вы сами или сосед: M, «Сигнал бедствия».");
    }
    if let Some(excess) = one.excess {
        menu.say(format!("С этим грузом он никуда не долетит: лишние {}.", mass_up(excess)));
        let label = format!("Выбросить лишнее, {}: на перелёт хватит", mass_up(excess));
        menu.add(label, Choice::Do(Command::Lighten { ship: id }));
    }
    if one.kind == ShipKind::Harvester && !report.hold.is_empty() {
        menu.add("Выбросить весь груз за борт", Choice::Do(Command::Dump { ship: id }));
    }
    menu
}

fn fly_page(view: &View, one: &ShipView) -> Menu {
    let mut menu = Menu::new(format!("{}: куда лететь", ship(one)));
    let mut go = |label: &str, to| menu.open(label, Page::Confirm(one.id, Order::Fly { to }, false));
    if one.kind == ShipKind::Harvester {
        go("Домой", Destination::Home);
    }
    go("На Цереру", Destination::Ceres);
    for other in view.harvesters().filter(|other| !other.home && other.id != one.id) {
        go(&format!("К {}", ship(other)), Destination::Ship(other.id));
    }
    go("За край карты. Там ничего нет", Destination::Point(Point::km(4_000_000, 0)));
    menu.open("К астероиду…", Page::FlyRock(one.id));
    if one.kind == ShipKind::Module {
        menu.say("Модуль возит с собой весь склад и тратит горючее на каждую тонну.");
        menu.say("Комбайны полетят следом, только если им приказать.");
    }
    menu
}

fn refuel_page(view: &View, one: &ShipView) -> Menu {
    let mut menu = Menu::new(format!("Заправить {}", ship(one)));
    let hold = &view.module().report.hold;
    let water = one.drive.burns_water();
    menu.say(format!("В баках {}.", mass(one.report.propellant)));
    if water {
        menu.say(format!("Двигатель {}, заливать надо воду.", engine(one.drive)));
        if one.home {
            menu.say(format!("На складе {}.", amount(Good::Water, hold[Good::Water])));
        } else {
            menu.say("Вдали от дома комбайн возьмёт воду из своего трюма.");
        }
    } else if one.home {
        menu.say(format!(
            "На складе {} и {}.",
            amount(Good::Methane, hold[Good::Methane]),
            amount(Good::Oxygen, hold[Good::Oxygen])
        ));
        menu.say("Прошу прощения, а сколько вы ещё собираетесь дышать?");
    }
    menu.say("Перед вылетом комбайн и сам доливает, сколько нужно на приказ.");
    let loads = if water { [1, 2, 5, 10, 50] } else { [1, 5, 10, 20, 50] };
    for tons in loads {
        let load = Mass::tons(tons);
        let mut label = if tons == 50 { "До полного".to_string() } else { format!("{tons} т") };
        if one.home && !water {
            let oxygen = hold[Good::Oxygen] - load.part(4, 5).min(hold[Good::Methane].part(4, 1));
            label = format!("{label:<11} дышать останется {}", days(world::breath_days(oxygen.or_zero())));
        }
        menu.add(label, Choice::Do(Command::Refuel { ship: one.id, mass: load }));
    }
    menu
}

fn drain_page(one: &ShipView) -> Menu {
    let mut menu = Menu::new(format!("Слить на склад: {}", ship(one)));
    let all = one.report.propellant;
    menu.say(format!("В баках {} {}. Всё вернётся на склад модуля.", mass(all), fuel_of(one.drive)));
    menu.say("Перед вылетом комбайн снова дольёт, сколько нужно на приказ.");
    menu.add("Всё", Choice::Do(Command::Drain { ship: one.id, mass: all }));
    for load in LOADS.map(Mass::tons).into_iter().filter(|load| *load < all) {
        menu.add(mass(load), Choice::Do(Command::Drain { ship: one.id, mass: load }));
    }
    menu
}

/// Выбранное словами: «2 т метана, бур, передатчик ×2».
pub fn picked(pick: &Warehouse) -> String {
    let goods = pick.goods.iter().map(|(good, mass)| amount(good, mass));
    let parts = Node::ALL.into_iter().filter_map(|part| match pick.parts.count(part) {
        0 => None,
        1 => Some(node(part).to_string()),
        count => Some(format!("{} ×{count}", node(part))),
    });
    goods.chain(parts).collect::<Vec<_>>().join(", ")
}

/// Что забрать с Цереры. Выбор хранится в самой странице.
fn collect_page(view: &View, one: &ShipView, pick: &Warehouse) -> Menu {
    let module = one.kind == ShipKind::Module;
    let mut menu = Menu::new("Что забрать с Цереры");
    let ready = &view.warehouse;
    // Пока выбирали, другой комбайн мог что-то увезти.
    let pick = ready.common(pick);
    let room = (one.upgrades.hold_capacity() - one.report.hold.total() - one.report.parts.mass()).or_zero();
    if ready.is_empty() {
        menu.say("Сейчас на складе Цереры для вас ничего нет.");
    } else if module {
        menu.say(format!("Ваш заказ весит {}. Модуль тратит топливо на каждую тонну.", mass(ready.mass())));
    } else {
        menu.say(format!("Ваш заказ весит {}, в трюм войдёт {}.", mass(ready.mass()), mass(room)));
    }
    if !module && pick.mass() > room {
        menu.say(format!("Выбрано {}: всё не поместится, запчасти погрузит первыми.", mass(pick.mass())));
    }
    if module {
        menu.add("Всё", Choice::Do(Command::PickUp));
    } else {
        let all = Page::Confirm(one.id, Order::Collect, false);
        menu.open("Всё, что поместится, и то, что купите по дороге", all);
    }
    let mark = |chosen| if chosen { "●" } else { "○" };
    for (what, all) in ready.goods.iter() {
        let chosen = pick.goods[what];
        let label =
            format!("{} {:<18}{:>7} из {}", mark(!chosen.is_zero()), good(what), mass(chosen), mass(all));
        menu.open(label, Page::CollectAmount(one.id, pick.clone(), what));
    }
    for part in Node::ALL {
        let (chosen, all) = (pick.parts.count(part), ready.parts.count(part));
        if all == 0 {
            continue;
        }
        // Каждое нажатие добавляет одну, а после последней снова ноль.
        let mut next = Warehouse { goods: pick.goods.clone(), ..Warehouse::default() };
        for other in Node::ALL {
            let count = if other == part { (chosen + 1) % (all + 1) } else { pick.parts.count(other) };
            (0..count).for_each(|_| next.parts.add(other));
        }
        let label = format!("{} {:<18}{chosen:>7} из {all}", mark(chosen > 0), node(part));
        menu.add(label, Choice::Turn(Page::Collect(one.id, next)));
    }
    if ready.is_empty() {
        return menu;
    }
    if pick.is_empty() {
        menu.add("Забрать выбранное", Choice::Explain("Сначала отметьте, что забрать".into()));
    } else {
        let label = format!("Забрать выбранное, {}", mass(pick.mass()));
        if module {
            menu.add(label, Choice::Do(Command::PickSome(pick)));
        } else {
            menu.open(label, Page::Confirm(one.id, Order::CollectSome(pick), false));
        }
    }
    menu
}

fn collect_amount(view: &View, ship: ShipId, pick: &Warehouse, what: Good) -> Menu {
    let all = view.warehouse.goods[what];
    let mut menu = Menu::new(format!("Сколько {} забрать", genitive(what)));
    menu.say(format!("На складе Цереры {}.", mass(all)));
    let mut add = |label: String, load: Mass| {
        let mut pick = pick.clone();
        pick.goods[what] = load;
        menu.add(label, Choice::Return(Page::Collect(ship, pick)));
    };
    add("Всё".into(), all);
    for load in LOADS.map(Mass::tons).into_iter().filter(|load| *load < all) {
        add(mass(load), load);
    }
    add("Нисколько".into(), Mass::ZERO);
    menu
}

/// Чем хорош и чем плох каждый двигатель.
fn engine_words(drive: Drive) -> &'static str {
    match drive {
        Drive::Methane => "миллион км за 12 сут, нужны метан и кислород",
        Drive::Ion => "втрое-впятеро дольше, зато хватает тонны воды",
        Drive::Fusion => "миллион км за 3–5 сут на воде, ещё и ток",
    }
}

/// Какие двигатели стоят: «Двигатель ионный», «Двигатели: ионный и термоядерный».
fn engines(one: &ShipView) -> String {
    match &one.spare {
        None => format!("Двигатель {}", engine(one.drive)),
        Some(spare) => format!("Двигатели: {} и {}", engine(one.drive), engine(spare.drive)),
    }
}

fn refit_page(view: &View, one: &ShipView) -> Menu {
    let mut menu = Menu::new(format!("{}: двигатель", ship(one)));
    menu.say(format!("{}. У вас {}.", engines(one), money(view.money)));
    menu.say(
        "Старый двигатель останется на Церере, а то, что в баках, она купит, если новому это не подходит.",
    );
    if one.drive.burns_water() && one.spare.is_none() {
        menu.say("Ионный и термоядерный можно поставить вместе: на каком лететь, решите в каждом приказе.");
    } else if one.spare.is_none() {
        menu.say("Ионный выгоден, когда комбайнов много и переработчик не успевает делать горючее на всех.");
    }
    let fitted = |drive| one.drive == drive || one.spare.as_ref().is_some_and(|spare| spare.drive == drive);
    for drive in Drive::ALL.into_iter().filter(|drive| !fitted(*drive)) {
        if one.drive.burns_water() && drive.burns_water() {
            let label =
                format!("Добавить {} к тому, что есть, {}", engine(drive), money(engine_price(drive)));
            menu.add(label, Choice::Do(Command::AddEngine { ship: one.id, drive }));
        }
        let label = format!(
            "{:<13}{:>12}  {}",
            capitalize(engine(drive)),
            money(engine_price(drive)),
            engine_words(drive)
        );
        menu.add(label, Choice::Do(Command::Refit { ship: one.id, drive }));
    }
    menu
}

fn repair_page(view: &View, one: &ShipView) -> Menu {
    let mut menu = Menu::new(format!("Починить: {}", ship(one)));
    menu.say("Нужна запчасть на борту или рядом. Исправный узел тоже можно заменить заранее.");
    for part in Node::ALL {
        let exists = match one.kind {
            ShipKind::Harvester => part != Node::Processor,
            ShipKind::Module => part != Node::Drill,
        };
        if !exists {
            continue;
        }
        let state = if one.report.broken.contains(&part) {
            "сломан".to_string()
        } else {
            format!("износ {}%", one.report.wear[part as usize])
        };
        let spare: u32 =
            beside(view, one).into_iter().chain([one]).map(|near| near.report.parts.count(part)).sum();
        let label = format!("{:<18} {state:<11} запчастей рядом {spare}", node(part));
        menu.add(label, Choice::Do(Command::Repair { ship: one.id, node: part }));
    }
    menu
}

fn confirm(game: &Game, view: &View, id: ShipId, order: &Order, repeat: bool, chosen: Option<Drive>) -> Menu {
    let Some(one) = view.ship(id) else { return Menu::new("Корабль не найден") };
    let drive = chosen.unwrap_or(one.drive);
    let one = &ShipView { drive, ..one.clone() };
    let view = &without_aid(view, order);
    let mut menu =
        Menu::new(format!("Приказ для {}", if one.kind == ShipKind::Module { "модуля" } else { ship(one) }));
    menu.say(format!("{}{}.", capitalize(&describe(order)), if repeat { ", и так по кругу" } else { "" }));
    // Медленному кораблю важно, каким каталог станет к прилёту.
    let to_rock = match order {
        Order::Mine { rock, .. } => Order::Fly { to: Destination::Rock(*rock) },
        other => other.clone(),
    };
    let slow = one.drive == Drive::Ion;
    let there = game.world.estimate_on(ME, id, &to_rock, drive).filter(|_| slow);
    let flight_time = there.map_or(0, |estimate| estimate.duration);
    match game.world.estimate_on(ME, id, order, drive) {
        None => menu.say("Корабль не отвечает. Приказ отправим, а услышит ли он, неизвестно."),
        Some(estimate) => {
            menu.say(format!("Займёт {}.", duration(estimate.duration)));
            for line in fuel_lines(view, one, &estimate) {
                menu.say(line);
            }
            // Если горючего не хватает, разговор о кислороде преждевременный.
            let left = estimate.breath_days;
            if !estimate.from_home.is_zero() && lack(view, one, &estimate).is_zero() && left < 365 {
                menu.say(format!(
                    "Прошу прощения, а вы долго ещё собираетесь дышать? Останется {}.",
                    days(left)
                ));
            }
        }
    }
    if one.in_touch && task(one).is_some() {
        menu.say("Новый приказ отменит тот, что он выполняет сейчас.");
    }
    if let Order::Mine { rock: id, .. } | Order::Fly { to: Destination::Rock(id) } = order
        && let Some(rock) = view.rock(*id)
        && rock.chart.radius(view.time + flight_time) >= world::balance::SEARCH_LIMIT
    {
        menu.say("Данные об астероиде старые, можно и не найти. Лучше сначала навести телескоп.");
    }
    let command = Command::Order { ship: id, order: order.clone(), repeat, drive: chosen };
    menu.add("Выполнять", Choice::Do(command));
    menu.add("Передумал", Choice::Close);
    if let Some(spare) =
        view.ship(id).and_then(|one| one.spare.as_ref().map(|spare| [one.drive, spare.drive]))
    {
        for which in Drive::ALL.into_iter().filter(|which| spare.contains(which)) {
            let mark = if which == drive { "●" } else { "○" };
            let cost = game.world.estimate_on(ME, id, order, which).map_or(String::new(), |estimate| {
                format!("{}, {} воды", duration(estimate.duration), mass(estimate.fuel))
            });
            let label = format!("{mark} {:<14}{cost}", capitalize(engine(which)));
            menu.add(label, Choice::Turn(Page::ConfirmOn(id, order.clone(), repeat, which)));
            if which == Drive::Ion {
                menu.head(Section::new("На чём лететь", (String::new(), Color::Gray)));
            }
        }
    }
    menu
}

/// Каким станет склад, когда с него заберут груз для соседа: на дорогу останется меньше.
fn without_aid(view: &View, order: &Order) -> View {
    let mut view = view.clone();
    if let Order::Deliver { aid: what, mass, .. } = order {
        for (good, mass) in what.portion(*mass).iter() {
            view.ships[0].report.hold.take(good, mass);
        }
    }
    view
}

/// Сколько горючего не хватает на вылет с обратной дорогой.
fn lack(view: &View, one: &ShipView, estimate: &world::Estimate) -> Mass {
    let short = if one.home || one.kind == ShipKind::Module {
        estimate.from_home - fuel_in(one.drive, &view.module().report.hold)
    } else if one.report.location == Location::At(Place::Ceres) {
        // Там докупит.
        Mass::ZERO
    } else {
        estimate.fuel - one.report.propellant
    };
    // Меньше килограмма – погрешность округления.
    if short < Mass::kg(1) { Mass::ZERO } else { short }
}

/// Хватает ли горючего, а если нет, то где его взять.
fn fuel_lines(view: &View, one: &ShipView, estimate: &world::Estimate) -> Vec<String> {
    if estimate.fuel.is_zero() {
        return Vec::new();
    }
    let hold = &view.module().report.hold;
    let ready = mass(fuel_in(one.drive, hold));
    let fuel = capitalize(fuel_of(one.drive));
    let lack = lack(view, one, estimate);
    let need = mass(estimate.fuel);
    let in_tanks = mass(one.report.propellant);
    let by_module = one.kind == ShipKind::Module;
    let mut lines = Vec::new();
    if by_module {
        lines.push(format!("{fuel} нужно {need}, на складе готово {ready}."));
    } else if one.home && !estimate.from_home.is_zero() {
        let from_home = mass(estimate.from_home);
        lines.push(format!("{fuel} нужно {need}: в баках {in_tanks}, ещё {from_home} возьмёт со склада."));
        lines.push(format!("На складе готово {ready}."));
    } else {
        lines.push(format!("{fuel} нужно {need}, в баках {in_tanks}."));
    }
    if lack.is_zero() {
        return lines;
    }
    lines.push(format!("Не хватает {}!", mass_up(lack)));
    if !one.report.hold.is_empty() && one.home && !by_module {
        lines.push(format!(
            "В трюме {}, и всё это полетит с ним. Если сначала выгрузить, хватит {}.",
            cargo(one),
            mass(estimate.fuel_if_unloaded)
        ));
    }
    if let Some(excess) = one.excess {
        lines.push(format!("Выбросьте лишнее, это есть в меню комбайна: {}.", mass_up(excess)));
    }
    if on_ceres(view) && (by_module || one.home) {
        // Модуль заправляют тем, на чём летает он сам. Комбайну с другим двигателем это не поможет.
        let same = one.drive.burns_water() == view.module().drive.burns_water();
        lines.push(match (same, one.drive.burns_water()) {
            (true, true) => "Воду продают здесь же: в меню модуля «Заправиться».".into(),
            (true, false) => "Горючее продают здесь же: в меню модуля «Заправиться».".into(),
            (false, true) => "Воду продают здесь же: C, «Купить», потом «Забрать заказ».".into(),
            (false, false) => "Метан и кислород продают здесь же: C, «Купить», потом «Забрать заказ».".into(),
        });
        return lines;
    }
    if one.drive.burns_water() {
        if by_module || one.home {
            lines.push(
                "Воду можно накопать на богатом углистом или ледяном астероиде или купить на Церере.".into(),
            );
        }
        return lines;
    }
    let advice = if by_module { throw_advice(view) } else { Vec::new() };
    if !advice.is_empty() {
        // Добывать ещё сырья бесполезно: оно тоже весит.
        lines.extend(advice);
        lines.push("Это в меню модуля: «Выбросить со склада».".into());
    } else if by_module || one.home {
        lines.push(how_to_make(view, lack));
    }
    lines
}

/// Сколько выбросить модулю, чтобы взлететь сейчас и после переработки сырья. Пусто – не поможет или не надо.
fn throw_advice(view: &View) -> Vec<String> {
    let report = &view.module().report;
    let parts = report.parts.mass();
    let Some(now) = ballast_to_throw(view.module().drive, &report.hold, parts) else { return Vec::new() };
    let mut lines = vec![format!("Склад слишком тяжёлый. Чтобы улететь сейчас, выбросьте {}.", mass_up(now))];
    let raw = fuel_from_raw(&report.hold);
    if raw >= Mass::tons(1) {
        let time = duration(raw.times(fuel_per_day(view.module().drive).per_second_of_day()));
        let later = match ballast_to_throw(view.module().drive, &after_processing(&report.hold), parts) {
            Some(later) => format!("хватит выбросить {}", mass_up(later)),
            None => "выбрасывать ничего не придётся".into(),
        };
        lines.push(format!("Если сначала сделать горючее из сырья ({time}), {later}."));
    }
    lines
}

const FUEL_UP: &str = "Заправиться…";

fn on_ceres(view: &View) -> bool {
    view.module().report.location == Location::At(Place::Ceres)
}

/// Горючее для модуля: сначала столько, сколько не хватает на перелёт, потом круглые числа.
fn fuel_up(view: &View) -> Menu {
    let mut menu = Menu::new("Заправить модуль");
    let report = &view.module().report;
    let drive = view.module().drive;
    let water = drive.burns_water();
    let per_ton = money(fuel_cents(drive) * 10);
    let what = if water {
        "воды стоит {}."
    } else {
        "горючего стоит {}: в ней метан и кислород."
    }
    .replace("{}", &per_ton);
    menu.say(format!("У вас {}. Тонна {what}", money(view.money)));
    menu.say(format!("На складе готово {}.", mass(fuel_in(drive, &report.hold))));
    if !view.warehouse.is_empty() {
        let order = mass(view.warehouse.mass());
        menu.say(format!("Сначала заберите заказ, {order}: здесь он не посчитан."));
        menu.add("Забрать заказ", Choice::Tweak(Command::PickUp));
    }
    let mut add = |load: Mass, tail: &str| {
        let cost = money(fuel_cents(drive) * load.whole_kg() / 100);
        let label = format!("{:>7}{cost:>13}{tail}", mass(load));
        menu.add(label, Choice::Do(Command::FuelUp { mass: load }));
    };
    let mut enough = Vec::new();
    let tails = if water {
        ["   хватит на миллион километров", "   хватит на миллион туда и обратно"]
    } else {
        ["   хватит на один перелёт", "   хватит на два: туда и обратно"]
    };
    for (flights, tail) in [1, 2].into_iter().zip(tails) {
        let load = fuel_to_add(drive, &report.hold, report.parts.mass(), flights);
        if load.is_zero() {
            enough.push(flights);
        } else {
            add(load, tail);
        }
    }
    for load in [5, 10, 20, 50].map(Mass::tons) {
        add(load, "");
    }
    match enough.len() {
        0 => {}
        1 if water => menu.say("На миллион километров уже хватит."),
        1 => menu.say("На один перелёт уже хватит."),
        _ if water => menu.say("На миллион километров туда и обратно уже хватит."),
        _ => menu.say("На два перелёта уже хватит."),
    }
    menu.say("Это для самого модуля с тем, что лежит на складе. Комбайны возьмут отсюда же.");
    menu
}

fn throw_good(view: &View) -> Menu {
    let mut menu = Menu::new("Выбросить со склада");
    let advice = throw_advice(view);
    if advice.is_empty() {
        menu.say("Расход горючего зависит от массы, а модуль везёт с собой весь склад.");
    }
    for line in advice {
        menu.say(line);
    }
    menu.say("Метан и кислород здесь не выбросить: это горючее и воздух.");
    let hold = &view.module().report.hold;
    for what in BALLAST.into_iter().filter(|what| hold[*what] >= Mass::kg(1)) {
        menu.open(format!("{:<14}{:>9}", capitalize(good(what)), mass(hold[what])), Page::ThrowAmount(what));
    }
    menu
}

fn throw_amount(view: &View, what: Good) -> Menu {
    let mut menu = Menu::new(format!("Выбросить: {}", good(what)));
    let report = &view.module().report;
    let all = report.hold[what];
    menu.say(format!("На складе {}. Обратно не вернуть. Справа – сколько за это дала бы Церера.", mass(all)));
    let mut add = |label: String, load: Mass, tail: &str| {
        let income = money(view.sell_cents(what) * load.whole_kg() / 100);
        let throw = Command::Throw { good: what, mass: load };
        menu.add(format!("{label:<10}{income:>12}{tail}"), Choice::Do(throw));
    };
    let excess = ballast_to_throw(view.module().drive, &report.hold, report.parts.mass());
    if let Some(excess) = excess.filter(|excess| *excess <= all) {
        add(mass_up(excess), excess, "   и горючего хватит на перелёт");
    }
    for load in [1, 5, 10, 20, 50].map(Mass::tons).into_iter().filter(|load| *load < all) {
        add(mass(load), load, "");
    }
    if all >= Mass::kg(1) {
        add("всё".into(), all, "");
    }
    menu
}

/// Как получить ещё столько горючего.
fn how_to_make(view: &View, lack: Mass) -> String {
    let hold = &view.module().report.hold;
    if fuel_from_raw(hold) < lack {
        let (water, hydrocarbons) = raw_for_fuel(lack);
        let missing: Vec<String> = [(Good::Water, water), (Good::Hydrocarbons, hydrocarbons)]
            .into_iter()
            .filter(|(good, need)| hold[*good] < *need)
            .map(|(good, need)| format!("{} {}", mass_up(need - hold[good]), genitive(good)))
            .collect();
        return format!("Чтобы его сделать, добудьте ещё {}.", missing.join(" и "));
    }
    let time = duration(lack.times(fuel_per_day(view.module().drive).per_second_of_day()));
    if view.base.processor == Processor::Fuel {
        format!("Сырьё есть, переработчик сделает это за {time}.")
    } else {
        format!("Сырьё есть. Включите переработчик на горючее (M), он управится за {time}.")
    }
}

/// Что выйдет из сырья на складе и за сколько, а если ничего, то чего не хватает.
fn forecast(view: &View, mode: Processor) -> Option<Result<(Mass, i64), Good>> {
    let hold = &view.module().report.hold;
    // Воду переработчик разлагает с одной скоростью в обоих режимах.
    let water_per_day = raw_for_fuel(fuel_per_day(view.module().drive)).0.per_second_of_day();
    let (made, water, missing) = match mode {
        Processor::Off => return None,
        Processor::Oxygen => (hold[Good::Water].part(8, 9), hold[Good::Water], Good::Water),
        Processor::Fuel => {
            let made = fuel_from_raw(hold);
            let missing = if hold[Good::Water] < Mass::kg(1) { Good::Water } else { Good::Hydrocarbons };
            (made, raw_for_fuel(made).0, missing)
        }
    };
    Some(if made < Mass::kg(1) { Err(missing) } else { Ok((made, water.times(water_per_day))) })
}

fn processor_state(view: &View) -> (String, Color) {
    let report = &view.module().report;
    let product = match view.base.processor {
        Processor::Off => return ("выключен".into(), Color::DarkGray),
        Processor::Fuel => "горючее",
        Processor::Oxygen => "кислород",
    };
    let trouble = |text: String| (text, Color::Yellow);
    if report.broken.contains(&Node::Processor) {
        return trouble("сломан".into());
    }
    // От батареи он не работает, только от панелей и термоядерного реактора.
    let reactor = view.module().drive == Drive::Fusion && !report.broken.contains(&Node::Engine);
    let flying = matches!(report.location, Location::Flying(_));
    if report.battery == 0 || (report.broken.contains(&Node::Panels) && (flying || !reactor)) {
        return trouble("стоит: нет энергии".into());
    }
    if flying && view.module().drive == Drive::Ion {
        return trouble("стоит: весь ток у двигателя".into());
    }
    match forecast(view, view.base.processor) {
        Some(Err(missing)) => trouble(format!("стоит: мало {}", genitive(missing))),
        _ => (format!("делает {product}"), Color::Green),
    }
}

/// Что делает принтер и какие запчасти уже есть.
fn printer(view: &View) -> Section {
    let report = &view.module().report;
    let job = match (&view.base.printing, view.base.casting) {
        (Some(job), _) => Some((format!("печатает {}", node(job.node)), job.left, PRINT_TIME)),
        (None, Some(left)) => Some(("отливает болванки".into(), left, CAST_TIME)),
        (None, None) => None,
    };
    let state = match &job {
        None => ("свободен".into(), Color::DarkGray),
        Some(_) if report.battery == 0 => ("стоит: нет энергии".into(), Color::Yellow),
        Some((what, left, _)) => (format!("{what}, ещё {}", duration(*left)), Color::Green),
    };
    let parts: Vec<String> = Node::ALL
        .into_iter()
        .filter_map(|part| match report.parts.count(part) {
            0 => None,
            1 => Some(node(part).into()),
            count => Some(format!("{} ×{count}", node(part))),
        })
        .collect();
    let parts = if parts.is_empty() { "нет".into() } else { parts.join(", ") };
    Section {
        done: job.map(|(_, left, whole)| (whole - left) * 100 / whole),
        note: Some(format!("Запчасти: {parts}")),
        ..Section::new("3D-принтер", state)
    }
}

fn module_page(game: &Game, view: &View) -> Menu {
    let module = view.module();
    let mut menu = Menu { ship: Some(module.id), ..Menu::new("Модуль") };
    let hold = &module.report.hold;
    // Каждый товар всегда на своей строке, даже если его нет: так глаз находит число сразу.
    let row = |label: &str, value: Mass| {
        format!("{label:<15}{:>8}", if value < Mass::kg(1) { "нет".into() } else { mass(value) })
    };
    for what in Good::ALL {
        menu.say(row(&capitalize(good(what)), hold[what]));
    }
    menu.say("");
    menu.say(row("Готово горючего", propellant_in(hold)));
    let mark = |mode| if view.base.processor == mode { "●" } else { "○" };
    for (mode, label) in [
        (Processor::Fuel, "вода и углеводороды → горючее"),
        (Processor::Oxygen, "вода → кислород"),
        (Processor::Off, "выключен"),
    ] {
        let label = match forecast(view, mode) {
            Some(Ok((made, time))) => format!("{label:<32}{:>8}  за {}", mass(made), duration(time)),
            Some(Err(missing)) => format!("{label:<32}мало {}", genitive(missing)),
            None => label.into(),
        };
        menu.add(format!("{} {label}", mark(mode)), Choice::Tweak(Command::SetProcessor(mode)));
        if mode == Processor::Fuel {
            menu.head(Section::new("Переработчик", processor_state(view)));
        }
    }
    menu.open("Напечатать запчасть…", Page::Print);
    menu.head(printer(view));
    if on_ceres(view) {
        menu.open(FUEL_UP, Page::FuelUp);
        menu.head(Section::new("Церера", ("модуль у причала".into(), Color::Green)));
        menu.open("Продать со склада…", Page::SellGood);
        menu.open("Забрать заказ…", Page::Collect(module.id, Warehouse::default()));
        menu.open("Двигатели…", Page::Refit(module.id));
    }
    menu.open("Починить модуль…", Page::Repair(module.id));
    let engine = if module.drive == Drive::Methane { String::new() } else { engines(module).to_lowercase() };
    menu.head(Section::new("Модуль", (engine, Color::Gray)));
    offer_return(&mut menu, game, view, module);
    menu.open("Лететь…", Page::Fly(module.id));
    offer_transfer(&mut menu, view, module);
    menu.open("Поделиться зарядом…", Page::Charge(module.id));
    menu.open("Выбросить со склада…", Page::ThrowGood);
    menu.open("Сигнал бедствия…", Page::Sos);
    menu.open("Защита от пиратов…", Page::Defence);
    menu
}

pub fn guest_name(view: &View, who: ProspectorId) -> &'static str {
    view.neighbour(who).map_or("Сосед", |one| neighbours::persona(one.persona).name)
}

pub fn guest_color(view: &View, who: ProspectorId) -> Color {
    view.neighbour(who).map_or(Color::White, |one| neighbours::persona(one.persona).color)
}

/// Долги словами: «5 т воды и 200 кг кислорода».
fn debts(list: &[Debt]) -> String {
    list.iter().map(|debt| neighbours::aid(debt.aid, debt.mass)).collect::<Vec<_>>().join(" и ")
}

fn neighbours_page(view: &View) -> Menu {
    let mut menu = Menu::new("Соседи");
    menu.say("Бывшие коллеги по Земле, теперь по Поясу. До каждого примерно неделя пути.");
    for one in &view.neighbours {
        let name = neighbours::persona(one.persona).name;
        let away = distance(one.place.distance(view.module().place));
        let state = match (&one.request, one.owed.as_slice(), one.owes.as_slice()) {
            _ if !one.alive => "больше не отвечает".into(),
            _ if one.silent => "молчит".into(),
            (Some(request), ..) => format!("просит {}", neighbours::aid(request.aid, request.mass)),
            (None, [], []) => "всё в порядке".into(),
            (None, [], owes) => format!("должен вам {}", debts(owes)),
            (None, owed, _) => format!("ждёт от вас {}", debts(owed)),
        };
        menu.open(format!("{name:<10}{away:>13}   {state}"), Page::Neighbour(one.id));
    }
    menu
}

fn neighbour_page(view: &View, id: ProspectorId) -> Menu {
    let Some(one) = view.neighbour(id) else { return Menu::new("Сосед не найден") };
    let persona = neighbours::persona(one.persona);
    let mut menu = Menu::new(persona.name);
    menu.say(format!("{}.", persona.was));
    menu.say(format!("До модуля {}.", distance(one.place.distance(view.module().place))));
    if !one.alive {
        menu.say("Модуль стоит пустой. Кактус кто-то должен поливать, но уже некому.");
        menu.add("Жаль", Choice::Close);
        return menu;
    }
    if one.silent {
        menu.say("На связь не выходит: может, передатчик, а может, батарея.");
    }
    if let Some(request) = one.request {
        let left = duration((request.until - view.time).max(0));
        menu.say(format!("Просит {}. Подождёт ещё {left}.", neighbours::aid(request.aid, request.mass)));
        let label = format!("Отвезти {}…", neighbours::aid(request.aid, request.mass));
        menu.open(label, Page::Deliver(id, request.aid, request.mass));
        menu.add("Отказать", Choice::Do(Command::Decline { who: id }));
    }
    for debt in &one.owed {
        let what = neighbours::aid(debt.aid, debt.mass);
        let left = debt.due - view.time;
        menu.say(if left > 0 {
            format!("За вами {what}, вернуть за {}.", duration(left))
        } else {
            format!("За вами {what}, и срок давно вышел.")
        });
        menu.open(format!("Вернуть долг, {what}…"), Page::Deliver(id, debt.aid, debt.mass));
    }
    if !one.owes.is_empty() {
        menu.say(format!("За соседом {}. Вернёт сам, когда накопит.", debts(&one.owes)));
    }
    if !one.trusts {
        menu.say("В долг больше не даст: верните прежний или ответьте на просьбу.");
    }
    for what in Aid::ALL {
        menu.open(format!("Попросить в долг {}…", neighbours::aid_name(what)), Page::Borrow(id, what));
    }
    menu
}

fn borrow_page(view: &View, id: ProspectorId, what: Aid) -> Menu {
    let name = guest_name(view, id);
    let mut menu = Menu::new(format!("{name}: сколько {} попросить", neighbours::aid_name(what)));
    menu.say("Привезёт комбайн соседа, примерно через неделю. Отвезти обратно надо будет самим.");
    menu.say(format!("Вернуть то же самое за {}.", duration(DEBT_TIME)));
    let loads = match what {
        Aid::Water => [1000, 2000, 5000, 10_000],
        Aid::Oxygen => [50, 100, 200, 500],
        Aid::Fuel => [1000, 2000, 5000, 10_000],
    };
    for mass in loads.map(Mass::kg) {
        let mut label = format!("{:>7}", crate::format::mass(mass));
        if what == Aid::Oxygen {
            label += &format!("   дышать {}", days(world::breath_days(mass)));
        }
        menu.add(label, Choice::Do(Command::Borrow { from: id, aid: what, mass }));
    }
    menu
}

/// Каким комбайном везти.
fn deliver_page(view: &View, to: ProspectorId, what: Aid, load: Mass) -> Menu {
    let mut menu = Menu::new(format!("Отвезти {}", neighbours::aid(what, load)));
    menu.say(format!(
        "Получает {}. Груз возьмут со склада модуля, дорога за ваш счёт.",
        guest_name(view, to)
    ));
    for one in view.harvesters() {
        let order = Order::Deliver { to, aid: what, mass: load };
        menu.open(ship_line(view, one), Page::Confirm(one.id, order, false));
    }
    if menu.items.is_empty() {
        menu.say("Везти не на чем.");
        menu.add("Жаль", Choice::Close);
    }
    menu
}

fn sos_page(view: &View) -> Menu {
    let mut menu = Menu::new("Сигнал бедствия");
    let wait = duration(SOS_WAIT);
    if let Some(arrive) = view.help_at {
        menu.say(format!("Сосед уже летит, будет через {}.", duration(arrive - view.time)));
        menu.add("Ждать", Choice::Close);
        return menu;
    }
    menu.say(format!("Соседи в беде не бросят и обязательно прилетят на помощь. Через {wait}."));
    menu.say(format!(
        "Привезут кислорода на {} и заправят застрявший комбайн, чтобы он пустым долетел домой.",
        days(SOS_BREATH_DAYS)
    ));
    let terms = if view.money < SOS_COST {
        "Таких денег у вас нет, поэтому запишут в долг: Церера будет удерживать половину с каждой продажи."
    } else {
        "Заплатить придётся сразу."
    };
    menu.say(format!("Стоит это {}. {terms}", money(SOS_COST)));
    if view.breath_days * DAY < SOS_WAIT {
        menu.say(format!("Кислорода у вас на {}. Сосед может не успеть.", days(view.breath_days)));
    }
    menu.add("Позвать на помощь", Choice::Do(Command::CallForHelp));
    menu.add("Справлюсь сам", Choice::Close);
    menu
}

/// Дежурный приказ и подпись к нему.
const GUARDS: [(Guard, &str); 3] = [
    (Guard::Fire, "Без меня: стрелять"),
    (Guard::Yield, "Без меня: отдать груз и не спорить"),
    (Guard::Watch, "Без меня: только доложить"),
];

/// Первый боевой пункт меню защиты: с него и начинается бой.
pub const FIRST_BATTLE_ITEM: usize = GUARDS.len() + 1;

fn defence_page(view: &View) -> Menu {
    let mut menu = Menu::new("Защита");
    match &view.raid {
        None => menu.say("Чисто. Дежурный приказ система выполнит сама, если кто-нибудь прилетит."),
        Some(raid) => {
            menu.say(whereabouts(view, raid));
            menu.say(if raid.confirmed {
                "Огонь разрешён, система целится всерьёз."
            } else {
                "Без разрешения система целится нехотя: вдруг там люди. Разрешите огонь."
            });
        }
    }
    menu.say("");
    let charge = view.module().report.battery;
    menu.say(format!("{:<15}{:>8}", "Болванки", view.base.slugs));
    menu.say(format!("{:<15}{:>8}  залпов хватит батарее", "Лазер", charge / LASER_ENERGY));
    let helpers = view.harvesters().filter(|ship| ship.home).count();
    menu.say(format!("{:<15}{helpers:>8}  стреляют вместе с модулем", "Комбайны дома"));
    for (guard, label) in GUARDS {
        let mark = if view.base.guard == guard { "●" } else { "○" };
        menu.add(format!("{mark} {label}"), Choice::Tweak(Command::Guard(guard)));
    }
    let cast = match view.base.casting {
        Some(left) => format!("Болванки отливаются, ещё {}", duration(left)),
        None => format!("Отлить {CAST_SLUGS} болванок: {} железа и сутки", mass(CAST_IRON)),
    };
    menu.add(cast, Choice::Tweak(Command::CastSlugs));
    if let Some(raid) = &view.raid {
        battle(&mut menu, view, raid);
    }
    menu
}

fn whereabouts(view: &View, raid: &RaidView) -> String {
    let away = distance(raid.distance);
    let left = duration(raid.arrive - view.time);
    match raid.phase {
        RaidPhase::Coasting => {
            format!("Возможно, метеорит. Позывных нет, до него {away}. Будет через {left}.")
        }
        RaidPhase::Braking => format!("Пираты тормозят, до них {away}. Будут через {left}."),
        RaidPhase::Boarding { until } => {
            format!("Пираты режут люк. Осталось {}.", seconds(until - view.time))
        }
        RaidPhase::Leaving { with_loot: true } => format!("Пираты улетают с вашим грузом, до них {away}."),
        RaidPhase::Leaving { with_loot: false } => format!("Пираты улетают, до них {away}."),
    }
}

/// Приказы боя. Стоят после дежурных и не пропадают по одному: иначе посреди боя под рукой окажется не та строка.
fn battle(menu: &mut Menu, view: &View, raid: &RaidView) {
    let state = |ready: i64, chance: Option<i64>, range: i64| match (chance, raid.phase) {
        (None, RaidPhase::Leaving { .. }) => "уже не достать".into(),
        (None, RaidPhase::Boarding { .. }) => "в упор не наводится".into(),
        (None, _) => format!("достанет с {}", distance(range)),
        (Some(_), _) if ready > view.time => format!("готовится, ещё {}", seconds(ready - view.time)),
        (Some(chance), _) => format!("попадёт с вероятностью {chance}%"),
    };
    let confirm = if raid.confirmed {
        "Огонь по кораблю разрешён"
    } else {
        "Разрешить огонь по кораблю"
    };
    menu.add(confirm, Choice::Tweak(Command::Defend(Defence::Confirm)));
    for (label, what, state) in [
        ("Залп лазером", Defence::Laser, state(raid.laser_ready, raid.laser_chance, LASER_RANGE)),
        ("Выстрел болванкой", Defence::Slug, state(raid.gun_ready, raid.slug_chance, SLUG_RANGE)),
    ] {
        menu.add(format!("{label:<18} {state}"), Choice::Tweak(Command::Defend(what)));
    }
    if !matches!(raid.phase, RaidPhase::Leaving { .. }) {
        menu.add("Отдать груз, и пусть улетают", Choice::Do(Command::Defend(Defence::Yield)));
    }
}

fn ceres_page(view: &View) -> Menu {
    let mut menu = Menu::new("Церера");
    if view.debt > 0 {
        menu.say(format!("Долг за помощь: {}. С каждой продажи удержат половину.", money(view.debt)));
    }
    let share = view.money * 100 / PENSION;
    menu.say(format!("У вас {}. До пенсии нужно {}, это {share}%.", money(view.money), money(PENSION)));
    if let Some(promo) = view.promo {
        menu.say(format!(
            "Акция: {} на {}% дороже, ещё {}.",
            good(promo.good),
            promo.percent,
            duration(promo.until - view.time)
        ));
    }
    let prices: Vec<String> = Good::ALL
        .into_iter()
        .map(|what| format!("{} {}", good(what), number(view.sell_cents(what) * 10)))
        .collect();
    menu.say(format!("Берут, кр за тонну: {}.", prices.join(", ")));
    if !view.warehouse.is_empty() {
        menu.say(format!("Ваш заказ ждёт на складе, {}.", mass(view.warehouse.mass())));
    }
    if !view.radio {
        menu.say("Связи с Церерой нет.");
    }
    if on_ceres(view) {
        menu.open("Заправить модуль…", Page::FuelUp);
    }
    for what in [Good::Oxygen, Good::Methane, Good::Iron, Good::Water] {
        let cents = price(what).buy.unwrap_or(0);
        let name = if what == Good::Water { "воду" } else { good(what) };
        menu.open(format!("Купить {name}, {} за тонну…", money(cents * 10)), Page::BuyGood(what));
    }
    for part in Node::ALL {
        let purchase = Purchase::Part(part);
        let cost = money(purchase.cost().unwrap_or(0));
        menu.add(format!("Запчасть: {}, {cost}", node(part)), Choice::Do(Command::Buy(purchase)));
    }
    let cost = money(Purchase::Harvester.cost().unwrap_or(0));
    menu.add(format!("Новый комбайн, {cost}. Прилетит сам"), Choice::Do(Command::Buy(Purchase::Harvester)));
    let cost = money(Purchase::IonHarvester.cost().unwrap_or(0));
    menu.add(
        format!("Он же с ионным двигателем, {cost}. Лететь будет месяц"),
        Choice::Do(Command::Buy(Purchase::IonHarvester)),
    );
    menu.open("Двигатели: какие бывают и где их ставят", Page::HelpAbout(ENGINES_HELP));
    menu
}

fn rocks_by_distance(view: &View) -> Vec<&RockView> {
    let here = view.module().place;
    let mut rocks: Vec<&RockView> = view.rocks.iter().collect();
    rocks.sort_by_key(|rock| (rock.place.distance(here), rock.chart.rock));
    rocks
}

/// Знак астероида на карте и в списках.
pub fn symbol(rock: &RockView) -> char {
    match rock.chart.kind {
        _ if rock.radius >= world::balance::SEARCH_LIMIT => '?',
        None => '·',
        Some(RockKind::RichCarbon) => 'o',
        Some(RockKind::Metal) => '#',
        Some(RockKind::Icy) => '*',
        Some(RockKind::DryCarbon | RockKind::Stony) => ',',
    }
}

/// Пояснение к спискам астероидов.
const ROCK_LIST: &str = "Ближние сверху. Справа – когда астероид видели: чем раньше, тем труднее его найти.";

/// Когда камень видели: «сейчас» или «130 сут назад».
pub fn seen(view: &View, one: &RockView) -> String {
    let age = view.time - one.chart.seen;
    // Рядом стоит наш корабль.
    if age == 0 { "сейчас".into() } else { format!("{} назад", short_duration(age)) }
}

pub fn rock_color(rock: &RockView) -> Color {
    match rock.chart.kind {
        Some(RockKind::Metal) => Color::Yellow,
        Some(RockKind::RichCarbon) => Color::Green,
        Some(RockKind::Icy) => Color::Cyan,
        None => Color::Gray,
        Some(RockKind::DryCarbon | RockKind::Stony) => Color::DarkGray,
    }
}

fn rock_line(view: &View, one: &RockView) -> String {
    let away = one.place.distance(view.module().place);
    let seen = seen(view, one);
    format!(
        "{} {}  {:<17} {:>12}   {seen}",
        symbol(one),
        rock(one.chart.rock),
        rock_kind(one.chart.kind),
        if away < 1000 { "дом".into() } else { distance(away) },
    )
}

pub fn rock_details(view: &View, one: &RockView) -> Vec<String> {
    let away = one.place.distance(view.module().place);
    let mut lines = vec![
        format!(
            "Состав: {}. {}, до Цереры {}.",
            rock_kind(one.chart.kind),
            if away < 1000 {
                "Вы здесь живёте".into()
            } else {
                format!("До модуля {}", distance(away))
            },
            distance(one.place.distance(Point::CERES)),
        ),
        if view.time == one.chart.seen {
            "Место известно точно: там стоит ваш корабль.".into()
        } else {
            format!(
                "Видели {} назад, теперь ищите в пределах {}.",
                duration(view.time - one.chart.seen),
                distance(one.radius)
            )
        },
    ];
    if let Some(deposit) = &one.chart.deposit {
        let list: Vec<String> = deposit.iter().map(|(good, mass)| amount(good, mass)).collect();
        lines.push(format!("Запас: {}.", if list.is_empty() { "пусто".into() } else { list.join(", ") }));
    }
    lines
}

fn mine_good(view: &View, ship: ShipId, id: RockId) -> Menu {
    let mut menu = Menu::new(format!("Что добывать у {}", rock(id)));
    let Some(one) = view.rock(id) else { return menu };
    for line in rock_details(view, one) {
        menu.say(line);
    }
    for what in Good::RAW {
        let possible = match one.chart.kind {
            None => true,
            Some(RockKind::RichCarbon) => matches!(what, Good::Water | Good::Hydrocarbons),
            Some(RockKind::Metal) => matches!(what, Good::Iron | Good::Nickel),
            Some(RockKind::Icy) => what == Good::Water,
            Some(_) => false,
        };
        if possible {
            menu.open(capitalize(good(what)), Page::MineAmount(ship, id, what));
        }
    }
    if one.chart.kind.is_none() {
        menu.say("Состав неизвестен, есть риск слетать зря. Спектрометр ответил бы за 8 часов.");
    } else if menu.items.is_empty() {
        menu.say("Просто камень, добывать тут нечего.");
        menu.add("Жаль", Choice::Close);
    }
    menu
}

/// Небесные тела в порядке `Body::ALL`.
fn bodies_page(view: &View) -> Menu {
    let mut menu = Menu::new("Просто посмотреть");
    menu.say("Пользы никакой, зато красиво. Снимок будет готов через час.");
    for body in Body::ALL {
        let name = planets::name(body);
        let Some(sight) = planets::sight(view, body) else {
            menu.add(
                format!("{name:<10} вы на ней"),
                Choice::Explain("Выйдите наружу и посмотрите под ноги".into()),
            );
            continue;
        };
        let away = distance(sight.distance);
        if sight.is_hidden() {
            let wait = match planets::days_hidden(view, body) {
                Some(left) => format!("рядом Солнце, покажется через {}", days(left)),
                None => "рядом Солнце, не видно".into(),
            };
            let why = Choice::Explain("Туда нельзя: телескоп смотрел бы почти на Солнце".into());
            menu.add(format!("{name:<10}{away:>13}   {wait}"), why);
        } else {
            let label = format!("{name:<10}{away:>13}   освещено {}%", sight.lit());
            menu.add(label, Choice::Do(Command::Observe(Look::Body(body))));
        }
    }
    menu
}

fn telescope_page(view: &View) -> Menu {
    let mut menu = Menu::new("Телескоп");
    if let Some(watch) = &view.base.telescope {
        menu.say(format!("Сейчас: {}, ещё {}.", look(view, watch.look), duration(watch.left)));
    }
    menu.say(ROCK_LIST);
    let survey = format!("Обзор неба: новые камни не дальше {} (2 сут)", distance(SURVEY_RANGE));
    menu.add(survey, Choice::Do(Command::Observe(Look::Survey)));
    for one in view.harvesters() {
        let label = format!("Тепловой: где {} и жив ли он (6 ч)", ship(one));
        menu.add(label, Choice::Do(Command::Observe(Look::Thermal(one.id))));
    }
    menu.open("Просто посмотреть: Церера, Земля и другие (1 ч)…", Page::Bodies);
    for one in rocks_by_distance(view) {
        menu.open(rock_line(view, one), Page::LookAt(one.chart.rock));
    }
    menu
}

pub fn look(view: &View, look: Look) -> String {
    match look {
        Look::Visible(id) => format!("{}, место", rock(id)),
        Look::Spectrum(id) => format!("{}, состав", rock(id)),
        Look::Thermal(id) => view.ship(id).map_or("корабль".into(), |one| ship(one).to_string()),
        Look::Survey => "обзор неба".into(),
        Look::Body(body) => planets::name(body).into(),
    }
}

/// Справка по темам. Каждая помещается на самый маленький экран.
const ENGINES_HELP: usize = 5;

pub const HELP: [(&str, &[&str]); 7] = [
    (
        "Как здесь жить",
        &[
            "Комбайн копает воду и углеводороды прямо под вами. Переработчик делает из них горючее или кислород.",
            "Горючее – это метан и кислород, и тот же кислород вы вдыхаете.",
            "Железо, никель, углеводороды, метан и даже воду можно продать на Церере.",
            "Железо-никелевый астероид есть не дальше 700 тыс. км. Найдите его спектрометром.",
            "Если не выбраться никак: M, «Сигнал бедствия».",
            "Ускорение само не сбрасывается. Сохраняется игра тоже сама, вернуться назад нельзя.",
        ],
    ),
    (
        "Окна и карта",
        &[
            "Tab и Shift+Tab выбирают окно, Enter раскрывает его и сворачивает. Журнал листают стрелки.",
            "Мышь: щёлкайте по окнам, пунктам меню, подсказкам внизу и знакам на карте. Колесо листает и меняет масштаб, правая кнопка – назад.",
            "O – настройки: там включаются разговоры в эфире и шутки Цереры, убавляется звук, отключаются окна.",
            "Карта: + и - меняют масштаб. Когда карта активна, стрелки её двигают, а 0 возвращает к модулю.",
            "Знаки: C Церера, @ модуль, < комбайн, & сосед, # железо, o углистый богатый, * лёд, запятая – просто камень, · состав неизвестен, ? данные устарели.",
        ],
    ),
    (
        "Телескоп",
        &[
            "Выберите окно телескопа клавишей Tab. Стрелки поворачивают его, + и - меняют увеличение, 0 возвращает к цели или к Церере.",
            "То, что в скобках [ ], попало в прицел. T – изучить: уточнить место или узнать состав.",
            "Из любого другого окна T открывает список всех астероидов. Там же обзор неба, который находит новые камни, и тепловой поиск комбайна.",
            "Когда телескоп рассмотрит камень, откроется снимок. Потом он есть в меню этого камня.",
            "На небе всё стоит по каталогу. Если данные старые, на самом деле камень может быть в стороне.",
        ],
    ),
    (
        "Радар",
        &[
            "R открывает и закрывает радар, + и - меняют дальность.",
            "Видит он недалеко, зато то, что есть на самом деле: и незнакомый камень, и комбайн, который замолчал, но летит домой.",
        ],
    ),
    (
        "Пираты",
        &[
            "Прилетают на богатый склад и громкие продажи. Факел виден за час до них, время само замедлится до ×60.",
            "B – защита. Дежурный приказ система выполнит сама, но целится нехотя: по людям ей нельзя. Разрешите огонь по кораблю.",
            "Лазер бьёт со 100 км и сажает батарею, болванка верна с 20 км. Болванки отливают из железа.",
            "Груз можно отдать. Это безопасно, но слух разойдётся. Если пираты войдут, можно погибнуть.",
            "Комбайн вдали от дома могут ограбить, а не последний – и угнать.",
            "Обзор неба иногда замечает их за несколько суток. Держите заряд, болванки и запасные панели.",
        ],
    ),
    (
        "Двигатели",
        &[
            "Меняют их на Церере: прилетите туда и откройте меню корабля. Там же можно вернуть метановый.",
            "Метановый есть у всех. Миллион километров за 12 суток, но горючего уходит почти столько же, сколько весит корабль.",
            "Ионный летит в три-пять раз дольше: чем тяжелее груз, тем медленнее. Тонны воды хватает на миллион километров. Ему нужны целые панели, и от пиратов на нём не уйти.",
            "Термоядерный: миллион километров за 3–5 суток, тоже на воде. Стоит как пенсия, зато на стоянке даёт ток.",
            "Ионный и термоядерный можно поставить вместе, тогда двигатель выбирают в каждом приказе.",
            "Повернуть назад можно, пока хватает топлива: обычно в первые минуты разгона. Пункт есть в меню корабля.",
        ],
    ),
    (
        "Соседи",
        &[
            "N – соседи. Они такие же старатели: копают, торгуют, отбиваются от пиратов и могут погибнуть.",
            "У них можно попросить в долг воды, кислорода или горючего. Привезут через неделю.",
            "Долг возвращают тем же товаром за 120 суток, везёте вы сами. Не вернёте – больше не дадут.",
            "Сосед тоже может попросить. Отказать можно, но второй отказ подряд он запомнит.",
            "Церера иногда платит дороже обычного. Об акции она объявит сама, а цены всегда есть в её меню: C.",
        ],
    ),
];

fn settings_page(settings: &Settings) -> Menu {
    let mut menu = Menu::new("Настройки");
    menu.say(
        "Скрытые записи не пропадают: включите обратно, и они на месте. Продажи и всё важное видно всегда.",
    );
    if settings.mute {
        menu.say(if cfg!(target_os = "linux") {
            "Звук не играет: нужна программа aplay (пакет alsa-utils) или play (sox)."
        } else {
            "Звук не играет: звуковая карта не отвечает."
        });
    }
    let mark = |on: bool| if on { "[x]" } else { "[ ]" };
    let mut line =
        |on, label: &str, switch| menu.add(format!("{} {label}", mark(on)), Choice::Switch(switch));
    line(settings.ether, "Журнал: разговоры в эфире", Switch::Ether);
    line(settings.ceres, "Журнал: шутки Цереры", Switch::Ceres);
    line(settings.good_news, "Журнал: добрые новости Цереры", Switch::GoodNews);
    line(settings.slow_down, "Время: замедлять до ×60, когда нападают пираты", Switch::SlowDown);
    line(settings.windows, "Окна: сообщать о важных событиях", Switch::Windows);
    if cfg!(not(target_arch = "wasm32")) {
        line(settings.mouse, "Мышь. С ней терминал не выделяет текст", Switch::Mouse);
    }
    for (volume, label) in [
        (Volume::All, "Звук: все события"),
        (Volume::Alarms, "Звук: только тревоги"),
        (Volume::Silence, "Звук выключен"),
    ] {
        let mark = if settings.volume == volume { "(•)" } else { "( )" };
        menu.add(format!("{mark} {label}"), Choice::Switch(Switch::Volume(volume)));
    }
    menu
}

fn help() -> Menu {
    let mut menu = Menu::new("Помощь");
    for (number, (title, _)) in HELP.iter().enumerate() {
        menu.open(*title, Page::HelpAbout(number));
    }
    menu
}

fn help_about(topic: usize) -> Menu {
    let (title, lines) = HELP[topic.min(HELP.len() - 1)];
    let mut menu = Menu::new(title);
    for line in lines {
        menu.say(*line);
    }
    menu.add("Понятно", Choice::Close);
    menu
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn text(page: &Page, game: &Game) -> String {
        build(page, game, &Settings::default()).text.join("\n")
    }

    fn trip(game: &Game) -> Page {
        let order = Order::Fly { to: Destination::Rock(game.view().rocks[1].chart.rock) };
        Page::Confirm(game.view().ships[1].id, order, false)
    }

    #[test]
    fn confirmation_explains_where_the_fuel_comes_from() {
        let game = Game::new(812);
        let text = text(&trip(&game), &game);
        assert!(text.contains("ещё 15,5 т возьмёт со склада"), "{text}");
        assert!(text.contains("На складе готово 40 т"), "{text}");
        assert!(!text.contains("Не хватает"), "{text}");
    }

    #[test]
    fn shortage_says_how_much_to_dig_and_what_the_cargo_costs() {
        let mut game = Game::new(812);
        let ship = game.view().ships[1].id;
        // За четверо суток он накопает 16 т воды.
        let rock = game.view().rocks[0].chart.rock;
        let dig = Order::Mine { rock, good: Good::Water, amount: Mass::tons(20), deliver: Depot::Home };
        game.execute(Command::Order { ship, order: dig, repeat: false, drive: None }).unwrap();
        game.speed = 4;
        game.advance(Duration::from_secs(4 * 24));
        let loaded = text(&trip(&game), &game);
        for part in ["Не хватает", "Если сначала выгрузить, хватит 15,5 т", "добудьте ещё", "отменит"]
        {
            assert!(loaded.contains(part), "нет «{part}»:\n{loaded}");
        }
        game.execute(Command::Unload { ship }).unwrap();
        assert!(!text(&trip(&game), &game).contains("Не хватает"));
    }

    /// Строка окна модуля про это, без лишних пробелов.
    /// Состояния переработчика и принтера.
    fn devices(game: &Game) -> [Section; 2] {
        let sections = build(&Page::Module, game, &Settings::default()).items.into_iter();
        let mut sections = sections.filter_map(|item| item.section);
        [sections.next().unwrap(), sections.next().unwrap()]
    }

    /// Пункт меню модуля, в котором есть этот текст.
    fn module_item(game: &Game, text: &str) -> String {
        let items = build(&Page::Module, game, &Settings::default()).items;
        let item = items.into_iter().find(|item| item.label.contains(text)).unwrap();
        item.label.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn module_on_ceres_is_offered_fuel_for_the_flight() {
        let mut save = serde_json::to_value(Game::new(812)).unwrap();
        save["world"]["ships"][0]["location"] = serde_json::json!({ "At": "Ceres" });
        save["world"]["ships"][0]["hold"][Good::Methane as usize] = 0.into();
        save["world"]["prospectors"][0]["money"] = 300_000.into();
        let mut game: Game = serde_json::from_value(save).unwrap();
        let labels = |game: &Game, page| -> Vec<String> {
            let items = build(&page, game, &Settings::default()).items;
            items.into_iter().map(|item| item.label).collect()
        };
        for page in [Page::Module, Page::Ceres] {
            assert!(labels(&game, page).iter().any(|label| label.starts_with("Заправить")));
        }
        assert!(!labels(&Game::new(812), Page::Module).iter().any(|label| label.starts_with("Заправить")));

        let (ship, rock) = (game.view().module().id, game.view().rocks[1].chart.rock);
        let fly = Page::Confirm(ship, Order::Fly { to: Destination::Rock(rock) }, false);
        assert!(text(&fly, &game).contains("Горючее продают здесь же"));
        // Купленное раньше сначала надо забрать, иначе купишь лишнее.
        game.execute(Command::Buy(Purchase::Good(Good::Methane, Mass::tons(1)))).unwrap();
        assert!(text(&Page::FuelUp, &game).contains("Сначала заберите заказ, 1 т"));
        let menu = build(&Page::FuelUp, &game, &Settings::default());
        assert_eq!(menu.items[0].label, "Забрать заказ");
        let Choice::Tweak(pick_up) = menu.items[0].choice.clone() else { panic!() };
        game.execute(pick_up).unwrap();

        let menu = build(&Page::FuelUp, &game, &Settings::default());
        assert!(menu.items[0].label.contains("на один перелёт") && menu.items[1].label.contains("на два"));
        let Choice::Do(buy) = menu.items[0].choice.clone() else { panic!() };
        game.execute(buy).unwrap();
        assert!(!text(&fly, &game).contains("Не хватает"));
        assert!(text(&Page::FuelUp, &game).contains("На один перелёт уже хватит"));
        assert!(labels(&game, Page::FuelUp)[0].contains("на два"));
    }

    #[test]
    fn heavy_module_is_told_what_to_throw() {
        let mut save = serde_json::to_value(Game::new(812)).unwrap();
        let tons = 1_000_000_000_000_i64;
        save["world"]["ships"][0]["hold"][Good::Hydrocarbons as usize] = (110 * tons).into();
        save["world"]["ships"][0]["hold"][Good::Water as usize] = (20 * tons).into();
        let mut game: Game = serde_json::from_value(save).unwrap();
        let ship = game.view().module().id;
        let order = Order::Fly { to: Destination::Ceres };
        let fly = Page::Confirm(ship, order.clone(), false);
        let advice = text(&fly, &game);
        for part in ["Не хватает", "Чтобы улететь сейчас, выбросьте", "Если сначала", "Выбросить со склада"]
        {
            assert!(advice.contains(part), "нет «{part}»:\n{advice}");
        }
        assert!(!advice.contains("добудьте") && !advice.contains("выгрузить"), "{advice}");

        game.execute(Command::Order { ship, order, repeat: false, drive: None }).unwrap();
        game.advance(Duration::from_secs(1));
        assert!(game.journal.entries().last().unwrap().text.contains("Если выбросить"));

        let menu = build(&Page::ThrowAmount(Good::Hydrocarbons), &game, &Settings::default());
        assert!(menu.items[0].label.contains("хватит на перелёт"), "{}", menu.items[0].label);
        let Choice::Do(throw) = menu.items[0].choice.clone() else { panic!() };
        game.execute(throw).unwrap();
        assert!(!text(&fly, &game).contains("Не хватает"));
        assert!(throw_advice(&game.view()).is_empty());
    }

    #[test]
    fn devices_say_what_they_are_doing() {
        let mut game = Game::new(812);
        let [processor, idle] = devices(&game);
        assert_eq!((processor.state.as_str(), idle.state.as_str()), ("выключен", "свободен"));
        assert_eq!((idle.done, idle.note.as_deref()), (None, Some("Запчасти: нет")));
        game.execute(Command::SetProcessor(Processor::Fuel)).unwrap();
        assert_eq!(devices(&game)[0].state, "стоит: мало воды");
        assert_eq!(devices(&game)[0].color, Color::Yellow);

        game.execute(Command::Print(Node::Panels)).unwrap();
        game.speed = 4;
        game.advance(Duration::from_secs(48));
        let [_, busy] = devices(&game);
        assert_eq!((busy.state.as_str(), busy.done), ("печатает солнечные панели, ещё 2 сут", Some(50)));
        game.advance(Duration::from_secs(49));
        assert_eq!(devices(&game)[1].note.as_deref(), Some("Запчасти: солнечные панели"));
    }

    fn module_row(game: &Game, label: &str) -> String {
        let page = text(&Page::Module, game);
        let row = page.lines().find(|line| line.starts_with(label));
        row.unwrap_or_else(|| panic!("нет «{label}»:\n{page}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn module_page_counts_ready_fuel() {
        let mut game = Game::new(812);
        assert_eq!(module_row(&game, "Готово горючего"), "Готово горючего 40 т");
        assert_eq!(module_item(&game, "→ горючее"), "○ вода и углеводороды → горючее мало воды");
        assert_eq!(module_item(&game, "→ кислород"), "○ вода → кислород мало воды");
        let (ship, rock) = (game.view().ships[1].id, game.view().rocks[0].chart.rock);
        for good in [Good::Water, Good::Hydrocarbons] {
            let order = Order::Mine { rock, good, amount: Mass::tons(5), deliver: Depot::Home };
            game.execute(Command::Order { ship, order, repeat: false, drive: None }).unwrap();
            game.speed = 4;
            game.advance(Duration::from_secs(4 * 24));
        }
        let more = module_item(&game, "→ горючее");
        assert!(more.contains("горючее 5,5 т за 4 сут"), "{more}");
        let oxygen = module_item(&game, "→ кислород");
        assert!(oxygen.contains("кислород 4,4 т за 4 сут"), "{oxygen}");
        game.execute(Command::SetProcessor(Processor::Fuel)).unwrap();
        assert_eq!(
            (devices(&game)[0].state.as_str(), devices(&game)[0].color),
            ("делает горючее", Color::Green)
        );
    }

    #[test]
    fn defence_lines_stay_in_place_when_the_raid_begins_and_ends() {
        let mut game = Game::new(812);
        let labels = |game: &Game| -> Vec<String> {
            let menu = build(&Page::Defence, game, &Settings::default());
            menu.items.into_iter().map(|item| item.label).collect()
        };
        let calm = labels(&game);
        assert_eq!(calm.len(), FIRST_BATTLE_ITEM);
        game.world.rehearse_raid(ME, 2 * world::HOUR);
        assert_eq!(labels(&game), calm, "пока радар не видит, меню молчит");
        game.speed = 3;
        game.advance(Duration::from_secs(9));
        let battle = labels(&game);
        assert_eq!(battle[..calm.len()], calm);
        assert!(battle[FIRST_BATTLE_ITEM].starts_with("Разрешить огонь"), "{battle:?}");
        game.execute(Command::Defend(Defence::Confirm)).unwrap();
        assert_eq!(labels(&game).len(), battle.len());
    }

    #[test]
    fn module_rows_fit_beside_the_picture() {
        // Воду накопали, а углеводородов нет: самая длинная строка.
        let mut game = Game::new(812);
        let (ship, rock) = (game.view().ships[1].id, game.view().rocks[0].chart.rock);
        let order = Order::Mine { rock, good: Good::Water, amount: Mass::tons(20), deliver: Depot::Home };
        game.execute(Command::Order { ship, order, repeat: false, drive: None }).unwrap();
        game.execute(Command::SetProcessor(Processor::Fuel)).unwrap();
        game.speed = 4;
        game.advance(Duration::from_secs(7 * 24));
        assert!(module_item(&game, "→ горючее").ends_with("мало углеводородов"));
        for line in text(&Page::Module, &game).lines() {
            assert!(line.chars().count() <= 41, "{line}");
        }
    }

    #[test]
    fn module_page_gives_every_good_its_own_row() {
        let mut game = Game::new(812);
        let page = text(&Page::Module, &game);
        let rows: Vec<&str> = page.lines().take(Good::ALL.len()).collect();
        let labels = ["Железо", "Никель", "Углеводороды", "Вода", "Метан", "Кислород"];
        for (row, label) in rows.iter().zip(labels) {
            assert!(row.starts_with(label), "{page}");
            assert_eq!(row.chars().count(), rows[0].chars().count(), "числа в столбик:\n{page}");
        }
        assert_eq!(module_row(&game, "Вода"), "Вода нет");
        assert_eq!(module_row(&game, "Железо"), "Железо 70 кг");
        game.execute(Command::Print(Node::Drill)).unwrap();
        let menu = build(&Page::Module, &game, &Settings::default());
        assert!(
            menu.items
                .iter()
                .filter_map(|item| item.section.as_ref())
                .any(|one| one.state.contains("бур, ещё 4 сут"))
        );
    }

    /// Партия, в которой у кораблей такие двигатели, а денег и воды вдоволь.
    fn game_with_engines(module: &str, harvester: &str, place: &str) -> Game {
        let mut save = serde_json::to_value(Game::new(812)).unwrap();
        for (ship, drive) in [module, harvester].into_iter().enumerate() {
            save["world"]["ships"][ship]["drive"] = drive.into();
            if place == "Ceres" {
                save["world"]["ships"][ship]["location"] = serde_json::json!({ "At": "Ceres" });
            }
        }
        save["world"]["ships"][0]["hold"][Good::Water as usize] = 30_000_000_000_000_i64.into();
        save["world"]["prospectors"][0]["money"] = 2_100_000.into();
        serde_json::from_value(save).unwrap()
    }

    fn labels(game: &Game, page: &Page) -> Vec<String> {
        build(page, game, &Settings::default()).items.into_iter().map(|item| item.label).collect()
    }

    #[test]
    fn engine_is_changed_only_on_ceres() {
        let has = |game: &Game, page: &Page| labels(game, page).iter().any(|label| label == "Двигатели…");
        let home = Game::new(812);
        let ship = home.view().ships[1].id;
        assert!(!has(&home, &Page::Ship(ship)) && !has(&home, &Page::Module));
        let mut game = game_with_engines("Methane", "Methane", "Ceres");
        assert!(has(&game, &Page::Ship(ship)) && has(&game, &Page::Module));

        let menu = build(&Page::Refit(ship), &game, &Settings::default());
        assert!(menu.items[0].label.starts_with("Ионный") && menu.items[0].label.contains("60 000 кр"));
        let Choice::Do(refit) = menu.items[0].choice.clone() else { panic!() };
        game.execute(refit).unwrap();
        game.advance(Duration::from_secs(1));
        assert!(game.journal.entries().iter().any(|entry| entry.text.contains("двигатель теперь ионный")));
        assert!(text(&Page::Ship(ship), &game).contains("Двигатель ионный"));
        assert!(labels(&game, &Page::Refit(ship))[0].starts_with("Метановый"));
    }

    #[test]
    fn water_engines_ask_for_water_and_not_for_fuel() {
        let game = game_with_engines("Fusion", "Ion", "Home");
        let order = Order::Fly { to: Destination::Ceres };
        for ship in &game.view().ships {
            let said = text(&Page::Confirm(ship.id, order.clone(), false), &game);
            assert!(said.contains("Воды нужно") && !said.contains("орючего"), "{said}");
            assert!(!said.contains("дышать") && !said.contains("Не хватает"), "{said}");
        }
        let game = game_with_engines("Ion", "Fusion", "Ceres");
        assert!(text(&Page::FuelUp, &game).contains("Тонна воды стоит 200 кр"));
        let harvester = game.view().ships[1].id;
        let [_, ion, fusion] = Drive::ALL.map(|drive| {
            labels(&game, &Page::Refit(harvester))
                .iter()
                .any(|label| label.starts_with(&capitalize(engine(drive))))
        });
        assert!(ion && !fusion, "нынешний двигатель не предлагают");
    }

    #[test]
    fn twin_engines_are_chosen_in_every_order() {
        let mut game = Game::new(812);
        let mut save = serde_json::to_value(&game).unwrap();
        let ship = &mut save["world"]["ships"][1];
        ship["drive"] = "Ion".into();
        ship["spare"] = serde_json::json!({"drive": "Fusion", "wear": world::Wear::default()});
        save["world"]["ships"][0]["hold"][3] = 40_000_000_000_000_i64.into();
        game = serde_json::from_value(save).unwrap();
        let id = game.view().ships[1].id;
        let order = Order::Fly { to: Destination::Ceres };
        let menu = build(&Page::Confirm(id, order, false), &game, &Settings::default());
        let labels: Vec<&str> = menu.items.iter().map(|item| item.label.as_str()).collect();
        assert!(labels[2].starts_with("● Ионный") && labels[3].starts_with("○ Термоядерный"), "{labels:?}");
        let Choice::Turn(page) = menu.items[3].choice.clone() else { panic!() };
        let menu = build(&page, &game, &Settings::default());
        assert!(menu.items[3].label.starts_with("●"), "{}", menu.items[3].label);
        let Choice::Do(command) = menu.items[0].choice.clone() else { panic!() };
        game.execute(command).unwrap();
        game.speed = 2;
        game.advance(Duration::from_secs(1));
        assert_eq!(game.view().ships[1].drive, Drive::Fusion);
    }
}
