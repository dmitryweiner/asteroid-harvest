//! Вид корабля: модуль и комбайн, мелко для меню и крупно для раскрытого окна.
//!
//! Рисунок показывает состояние: факел, бур, груз, горючее, поломки. Знает он ровно то, что знает старатель, поэтому
//! молчащий корабль нарисован тусклым и таким, каким его видели в последний раз.

use std::time::Duration;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use world::{
    Drive, Good, Leg, Location, Mass, Node, Order, Place, Processor, ShipKind, ShipView, Stock, Time, View,
    fuel_in,
};

use crate::format::{duration, good, mass};

// Буквы в рисунках – то, что меняется:
// P панели, E и e двигатель, T, Y, y антенна, D бур, F горючее, C груз, X переработчик, W окна, N имя,
// L факел, G грунт, M то и другое. Остальное – корпус, он рисуется как есть.

const SMALL_HARVESTER: &str = "
      PPPPPPPPP  T  PPPPPPPPP
      PPPPPPPPP  T  PPPPPPPPP
     ┌────┴──────┴──────┴────┐
LLLLeE│FFFFFFFFFF│CCCCCCCCCCC│
LLLLeE│FFFFFFFFFF│CCCCCCCCCCC│
     └─┬─NNNNNNN─┬┬───────┬──┘
      ─┴─        DD      ─┴─
   GGGGGGGGGGGGGGGGGGGGGGGGGGG";

const SMALL_MODULE: &str = "
PPPPPPPPP     T     PPPPPPPPP
PPPPPPPPP  ┌──┴──┐  PPPPPPPPP
PPPPPPPPP══╡ W W ╞══PPPPPPPPP
PPPPPPPPP  ├──┬──┤  PPPPPPPPP
PPPPPPPPP  │XX│FF│  PPPPPPPPP
           └┬eEe┬┘
           ─┴LLL┴─
GGGGGGGGGGGGGMMMGGGGGGGGGGGGG";

const BIG_HARVESTER: &str = "
     PPPPPPPPPPPPP  YTy  PPPPPPPPPPPPP
     PPPPPPPPPPPPP   T   PPPPPPPPPPPPP
     PPPPPPPPPPPPP   T   PPPPPPPPPPPPP
           ╤╤        T        ╤╤
       ╔═══╧╧════════╧══╤═════╧╧══════╗
  LLL/E║FFFFFFFFFFFFFFFF│CCCCCCCCCCCCC║
LLLLeEE║FFFFFFFFFFFFFFFF│CCCCCCCCCCCCC║
LLLLeEE║FFFFFFFFFFFFFFFF│CCCCCCCCCCCCC║
  LLL\\E║FFFFFFFFFFFFFFFF│CCCCCCCCCCCCC║
       ╚══╤══NNNNNNN══╤═╧╤═════════╤══╝
          │           │DD│         │
         ─┴─           DD         ─┴─
    GGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGG";

const BIG_MODULE: &str = "
PPPPPPPPPPPP      YTy      PPPPPPPPPPPP
PPPPPPPPPPPP       T       PPPPPPPPPPPP
PPPPPPPPPPPP   ╔═══╧═══╗   PPPPPPPPPPPP
PPPPPPPPPPPP   ║ W W W ║   PPPPPPPPPPPP
PPPPPPPPPPPP═══╣       ╠═══PPPPPPPPPPPP
PPPPPPPPPPPP═══╣ W W W ╠═══PPPPPPPPPPPP
PPPPPPPPPPPP   ╠═══╤═══╣   PPPPPPPPPPPP
PPPPPPPPPPPP   ║XXX│FFF║   PPPPPPPPPPPP
PPPPPPPPPPPP   ║XXX│FFF║   PPPPPPPPPPPP
               ╚╤═╧╧╧═╤╝
                │eEEEe│
               ─┴─LLL─┴─
GGGGGGGGGGGGGGGGGGMMMGGGGGGGGGGGGGGGGGG";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Big,
}

impl Size {
    /// Ширина и высота, в которые помещается любой корабль.
    pub const fn cells(self) -> (u16, u16) {
        match self {
            Size::Small => (30, 8),
            Size::Big => (39, 13),
        }
    }

    fn art(self, kind: ShipKind) -> impl Iterator<Item = &'static str> {
        let art = match (self, kind) {
            (Size::Small, ShipKind::Harvester) => SMALL_HARVESTER,
            (Size::Small, ShipKind::Module) => SMALL_MODULE,
            (Size::Big, ShipKind::Harvester) => BIG_HARVESTER,
            (Size::Big, ShipKind::Module) => BIG_MODULE,
        };
        art.lines().skip(1)
    }
}

/// Чем корабль занят в ту минуту, которая нарисована.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doing {
    SpeedingUp,
    /// Большую часть пути двигатель выключен.
    Coasting,
    Braking,
    Digging(Good),
    Standing,
    Drifting,
}

/// Минута, которая нарисована: у молчащего корабля – последняя известная.
fn moment(view: &View, ship: &ShipView) -> Time {
    if ship.in_touch { view.time } else { ship.report.time }
}

fn stage(leg: &Leg, now: Time) -> Doing {
    // На коротком перелёте разгон – половина пути, а у ионного двигателя так всегда.
    let burn = leg.thrust.min((leg.arrive - leg.depart) / 2);
    if now < leg.depart {
        // Повернул назад и ещё гасит прежнюю скорость.
        Doing::Braking
    } else if now - leg.depart < burn {
        Doing::SpeedingUp
    } else if leg.arrive - now <= burn {
        Doing::Braking
    } else {
        Doing::Coasting
    }
}

fn doing(view: &View, ship: &ShipView) -> Doing {
    let report = &ship.report;
    match &report.location {
        Location::Flying(leg) => stage(leg, moment(view, ship)),
        Location::At(Place::Void(_)) => Doing::Drifting,
        Location::At(place) => match report.task.as_ref().map(|task| &task.order) {
            Some(Order::Mine { rock, good, .. })
                if *place == Place::Rock(*rock)
                    && report.battery > 0
                    && !report.broken.contains(&Node::Drill) =>
            {
                Doing::Digging(*good)
            }
            _ => Doing::Standing,
        },
    }
}

/// Подпись под рисунком.
pub fn caption(view: &View, ship: &ShipView) -> String {
    if !ship.in_touch {
        return format!("Таким его видели {} назад", duration(view.time - ship.report.time));
    }
    if ship.report.battery == 0 {
        return "Темно: батарея пуста".into();
    }
    match doing(view, ship) {
        Doing::SpeedingUp if ship.drive == Drive::Ion => "Разгоняется. Не сразу заметно".into(),
        Doing::Braking if ship.drive == Drive::Ion => "Тормозит. Это надолго".into(),
        Doing::SpeedingUp => "Разгоняется".into(),
        Doing::Coasting => "Летит по инерции, двигатель выключен".into(),
        Doing::Braking => "Тормозит: развернулся двигателем вперёд".into(),
        Doing::Digging(what) => format!("Бурит: {}", good(what)),
        Doing::Standing if ship.report.location == Location::At(Place::Ceres) => "Стоит на опорах".into(),
        // На стометровом камне тяжести почти нет.
        Doing::Standing => "Держится за камень якорями".into(),
        Doing::Drifting => "Висит в пустоте".into(),
    }
}

/// Каким знаком и цветом рисовать сырьё: и в трюме, и на снимке астероида.
pub fn good_look(good: Good) -> (char, Color) {
    match good {
        Good::Iron => ('#', Color::Yellow),
        Good::Nickel => ('*', Color::White),
        Good::Hydrocarbons => ('%', Color::Green),
        Good::Water => ('~', Color::Cyan),
        Good::Methane | Good::Oxygen => ('=', Color::LightBlue),
    }
}

/// Чем заполнены клетки, если всего их `cells`, а помещается в них `full`. Любая малость занимает хотя бы клетку.
fn filling(stock: &Stock, full: Mass, cells: usize) -> Vec<Good> {
    let mut filled = Vec::new();
    for (good, mass) in stock.iter() {
        let share = (mass.whole_kg() * cells as i64 / full.whole_kg().max(1)).max(1);
        filled.extend(std::iter::repeat_n(good, share as usize));
    }
    filled.truncate(cells);
    filled
}

/// Рисует корабль в левом верхнем углу `area`. `clock` – настоящее время без пауз, по нему всё движется.
pub fn draw(buffer: &mut Buffer, area: Rect, size: Size, view: &View, ship: &ShipView, clock: Duration) {
    let report = &ship.report;
    let doing = doing(view, ship);
    let powered = report.battery > 0;
    let on_ground = matches!(report.location, Location::At(Place::Rock(_) | Place::Ceres));
    let burning = matches!(doing, Doing::SpeedingUp | Doing::Braking);
    // Молчащий корабль неподвижен: мы видим только воспоминание.
    let beat = if ship.in_touch { clock.as_millis() as u64 / 120 } else { 0 };
    let module = ship.kind == ShipKind::Module;

    let count = |letter| size.art(ship.kind).flat_map(str::chars).filter(|one| *one == letter).count();
    let cargo =
        if module { Vec::new() } else { filling(&report.hold, ship.upgrades.hold_capacity(), count('C')) };
    let (fuel, tank) = if module {
        (fuel_in(ship.drive, &report.hold), Mass::tons(40))
    } else {
        (report.propellant, ship.upgrades.tank_capacity())
    };
    let tanks = count('F');
    let fuel_cells =
        (fuel.whole_kg() * tanks as i64 + tank.whole_kg() - 1).div_euclid(tank.whole_kg()).max(0) as usize;
    let mut name = ship.name.chars();
    // Клетки груза и горючего считаем с конца: полнота растёт снизу.
    let (mut cargo_left, mut fuel_left) = (count('C'), tanks);

    for (y, row) in size.art(ship.kind).enumerate() {
        for (x, letter) in row.chars().enumerate() {
            let flicker = (x as u64 * 7 + y as u64 * 3 + beat) % 5;
            let node = match letter {
                'P' => Some(Node::Panels),
                'E' | 'e' => Some(Node::Engine),
                'T' | 'Y' | 'y' => Some(Node::Transmitter),
                'D' => Some(Node::Drill),
                'X' => Some(Node::Processor),
                _ => None,
            };
            let ground = ('▄', Color::DarkGray);
            let flame = match flicker {
                // Ионный факел тусклый и ровный, термоядерный – бело-голубой.
                0..=2 if ship.drive == Drive::Ion => ('░', Color::Blue),
                _ if ship.drive == Drive::Ion => (' ', Color::Reset),
                0 | 1 if ship.drive == Drive::Fusion => ('█', Color::White),
                2 | 3 if ship.drive == Drive::Fusion => ('▓', Color::LightCyan),
                _ if ship.drive == Drive::Fusion => ('▒', Color::LightBlue),
                0 | 1 => ('▓', Color::LightYellow),
                2 => ('▒', Color::Yellow),
                3 => ('░', Color::LightRed),
                _ => (' ', Color::Reset),
            };
            let (symbol, color) = match letter {
                ' ' => continue,
                'P' => ('▒', Color::Blue),
                'E' => ('█', Color::Gray),
                'e' => (if module { '▀' } else { '<' }, Color::Gray),
                'T' => ('│', Color::Gray),
                'Y' => ('\\', Color::Gray),
                'y' => ('/', Color::Gray),
                'D' if matches!(doing, Doing::Digging(_)) => {
                    (if (y as u64 + beat).is_multiple_of(2) { '╫' } else { '║' }, Color::White)
                }
                // Бур убран, если под кораблём ничего нет.
                'D' if !on_ground => continue,
                'D' => ('║', Color::Gray),
                'L' if burning => flame,
                'M' if burning => flame,
                'L' => continue,
                'G' | 'M' if on_ground => ground,
                'G' | 'M' => continue,
                'W' if powered => ('■', Color::LightYellow),
                'W' => ('□', Color::DarkGray),
                'X' if powered && view.base.processor != Processor::Off && !view.base.starved => {
                    (if flicker < 2 { '▓' } else { '▒' }, Color::LightGreen)
                }
                'X' => ('░', Color::DarkGray),
                'N' => (name.next().unwrap_or('─'), Color::White),
                'F' => {
                    fuel_left -= 1;
                    if fuel_left < fuel_cells { ('▓', Color::LightBlue) } else { ('░', Color::DarkGray) }
                }
                'C' => {
                    cargo_left -= 1;
                    cargo.get(cargo_left).map_or(('░', Color::DarkGray), |good| good_look(*good))
                }
                hull => (hull, Color::Gray),
            };
            // Сломанный узел виден и без цвета: он перечёркнут.
            let broken = node.is_some_and(|node| report.broken.contains(&node));
            let (symbol, color) = match () {
                _ if broken => (if (x + y) % 2 == 0 { 'x' } else { symbol }, Color::LightRed),
                _ if !ship.in_touch => (symbol, Color::DarkGray),
                _ => (symbol, color),
            };
            let place = (area.x + x as u16, area.y + y as u16);
            if area.contains(place.into())
                && let Some(cell) = buffer.cell_mut(place)
            {
                cell.set_char(symbol).set_fg(color);
            }
        }
    }
}

/// Что лежит в трюме и баках, для подписи к крупному рисунку.
pub fn load(ship: &ShipView) -> String {
    match ship.kind {
        ShipKind::Harvester => {
            format!("баки {} из {}", mass(ship.report.propellant), mass(ship.upgrades.tank_capacity()))
        }
        ShipKind::Module if ship.drive.burns_water() => {
            format!("воды {}", mass(fuel_in(ship.drive, &ship.report.hold)))
        }
        ShipKind::Module => format!("горючего готово {}", mass(fuel_in(ship.drive, &ship.report.hold))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use world::{Command, Depot, Destination, HOUR};

    const SIZES: [Size; 2] = [Size::Small, Size::Big];

    fn drawn(view: &View, ship: usize, size: Size) -> String {
        let (width, height) = size.cells();
        let area = Rect::new(0, 0, width, height);
        let mut buffer = Buffer::empty(area);
        draw(&mut buffer, area, size, view, &view.ships[ship], Duration::ZERO);
        let row = |y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>() + "\n";
        (0..height).map(row).collect()
    }

    fn game_with(order: Order, hours: i64) -> Game {
        let mut game = Game::new(812);
        let ship = game.view().ships[1].id;
        game.execute(Command::Order { ship, order, repeat: false, drive: None }).unwrap();
        for _ in 0..hours * HOUR {
            game.world.tick();
        }
        game
    }

    #[test]
    fn every_picture_fits_its_size() {
        for size in SIZES {
            let (width, height) = size.cells();
            for kind in [ShipKind::Harvester, ShipKind::Module] {
                let widest = size.art(kind).map(|row| row.chars().count()).max().unwrap();
                assert!(widest <= width as usize, "{size:?} {kind:?}: {widest}");
                assert_eq!(size.art(kind).count(), height as usize, "{size:?} {kind:?}");
                // Имени комбайна хватает места.
                let letters = size.art(kind).flat_map(str::chars).filter(|letter| *letter == 'N').count();
                assert_eq!(letters, if kind == ShipKind::Harvester { 7 } else { 0 });
            }
        }
    }

    #[test]
    fn harvester_has_its_name_and_stands_on_the_ground() {
        let view = Game::new(812).view();
        for size in SIZES {
            let text = drawn(&view, 1, size);
            assert!(text.contains("YOLO812") && text.contains("▄▄▄"), "{text}");
        }
        assert_eq!(caption(&view, &view.ships[1]), "Держится за камень якорями");
    }

    #[test]
    fn engine_burns_only_near_the_ends_of_the_flight() {
        let to_ceres = || Order::Fly { to: Destination::Ceres };
        let game = game_with(to_ceres(), 1);
        let Location::Flying(leg) = game.view().ships[1].report.location.clone() else {
            panic!("не летит")
        };
        assert_eq!(stage(&leg, leg.depart), Doing::SpeedingUp);
        assert_eq!(stage(&leg, leg.depart + 2 * HOUR), Doing::Coasting);
        assert_eq!(stage(&leg, leg.arrive - 60), Doing::Braking);
        let coasting = game_with(to_ceres(), 3).view();
        assert!(caption(&coasting, &coasting.ships[1]).contains("по инерции"));
        assert!(!drawn(&coasting, 1, Size::Big).contains('▄'), "под летящим кораблём ничего нет");
    }

    #[test]
    fn hold_fills_up_while_digging() {
        let rock = Game::new(812).view().rocks[0].chart.rock;
        let order = Order::Mine { rock, good: Good::Water, amount: Mass::tons(20), deliver: Depot::Home };
        let cells = |hours| {
            let view = game_with(order.clone(), hours).view();
            assert_eq!(caption(&view, &view.ships[1]), "Бурит: вода");
            drawn(&view, 1, Size::Big).matches('~').count()
        };
        let (little, half) = (cells(1), cells(60));
        assert!(little >= 1 && (24..=28).contains(&half), "{little} {half}");
    }

    #[test]
    fn broken_nodes_are_crossed_out_and_silent_ships_are_dim() {
        let mut view = Game::new(812).view();
        view.ships[1].report.broken = vec![Node::Panels];
        assert!(drawn(&view, 1, Size::Small).contains("x▒x"));
        view.time += 3 * world::DAY;
        view.ships[1].in_touch = false;
        assert_eq!(caption(&view, &view.ships[1]), "Таким его видели 3 сут назад");
    }
}
