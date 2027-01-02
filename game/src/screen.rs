//! Рисование экрана.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Widget, Wrap};
use world::balance::PENSION;
use world::{Drive, Location, Look, Place, Point, RaidPhase, ShipKind, ShipView, View};

use crate::app::{App, Picture, Target};
use crate::format::*;
use crate::game::SPEEDS;
use crate::input::KeyCode;
use crate::journal::{Entry, PIRATES, Tone};
use crate::menu::{self, Section};
use crate::notice::{Mood, Notice};
use crate::palette;
use crate::planet_picture;
use crate::planets;
use crate::portrait::{self, Size};
use crate::radar;
use crate::rock_picture;
use crate::sky;
use crate::windows::Window;

/// Наименьший терминал, в котором помещаются все панели.
pub const MIN_WIDTH: u16 = 80;
pub const MIN_HEIGHT: u16 = 24;

const BORDER: Style = Style::new().fg(Color::DarkGray);

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    app.begin_frame();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let text = format!(
            "Окно {}×{}, а пульту нужно хотя бы {MIN_WIDTH}×{MIN_HEIGHT}. Растяните, пожалуйста.",
            area.width, area.height
        );
        frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), area);
        return;
    }
    let view = &app.game.view();
    if app.over {
        return draw_end(frame, area, app, view);
    }
    let [header, top, bottom] =
        Layout::vertical([Constraint::Length(2), Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    draw_header(frame, header, app, view);
    if let Some(picture) = app.picture {
        let title = match picture {
            Picture::Rock(id) => rock(id),
            Picture::Body(body) => planets::name(body).into(),
        };
        let block = panel(format!("Снимок: {title}"))
            .border_type(BorderType::Double)
            .border_style(Style::new().fg(Color::White));
        let inner = block.inner(top);
        zone(app, top, Target::Key(KeyCode::Esc));
        frame.render_widget(block, top);
        match picture {
            Picture::Rock(id) => {
                if let Some(one) = view.rock(id) {
                    rock_picture::draw(frame, inner, view, one, app.clock);
                }
            }
            Picture::Body(body) => planet_picture::draw(frame, inner, view, body, app.clock),
        }
    } else if app.radar.open {
        let block = panel(format!("Радар, до {}", distance(app.radar.range())))
            .border_type(BorderType::Double)
            .border_style(Style::new().fg(Color::White));
        let inner = block.inner(top);
        frame.render_widget(block, top);
        radar::draw(frame, inner, &app.radar, view);
    } else if app.expanded {
        draw_window(frame, top, app, view, app.window);
    } else {
        // Сначала строки, потом столбцы: так рамки соседних окон всегда на одной линии.
        let columns = Layout::horizontal([Constraint::Fill(5), Constraint::Fill(3)]);
        let [upper, lower] = Layout::vertical([Constraint::Fill(1), Constraint::Length(7)]).areas(top);
        let [journal, map] = columns.areas(upper);
        let [telescope, ships] = columns.areas(lower);
        draw_window(frame, journal, app, view, Window::Journal);
        draw_window(frame, map, app, view, Window::Map);
        draw_window(frame, ships, app, view, Window::Ships);
        draw_window(frame, telescope, app, view, Window::Telescope);
    }
    draw_hints(frame, bottom, app);
    draw_menu(frame, top, app);
    if let Some(notice) = app.notice() {
        draw_notice(frame, top, app, notice);
    }
}

/// Запоминает, что здесь можно нажать мышью.
fn zone(app: &App, area: Rect, target: Target) {
    app.zones.borrow_mut().push((area, target));
}

const JOURNAL_SETTINGS: &str = " O – настройки ";

fn draw_window(frame: &mut Frame, area: Rect, app: &App, view: &View, window: Window) {
    let title = match window {
        Window::Journal if app.scroll > 0 => "Журнал, листаем назад (End – к последним)".into(),
        Window::Journal => "Журнал".into(),
        Window::Map => format!("Карта, ±{}", distance(app.eye.radius())),
        Window::Ships => "Корабли".into(),
        Window::Telescope => format!("Телескоп, поле {}°", app.sky.field()),
    };
    let mut block = panel(title.clone());
    if window == app.window {
        // Активное окно заметно и без цвета: у него двойная рамка.
        block = panel(title).border_type(BorderType::Double).border_style(Style::new().fg(Color::White));
    }
    if window == Window::Journal {
        let hovered = app.points_at(Target::Key(KeyCode::Char('o')));
        let color = if hovered { Color::White } else { Color::DarkGray };
        block = block.title(Line::from(JOURNAL_SETTINGS.fg(color)).right_aligned());
    }
    zone(app, area, Target::Window(window));
    zone(app, Rect { height: 1, ..area }, Target::Title(window));
    if window == Window::Journal {
        let width = JOURNAL_SETTINGS.chars().count() as u16;
        let place = Rect { x: area.right() - 1 - width, width, height: 1, ..area };
        zone(app, place, Target::Key(KeyCode::Char('o')));
    }
    if window != app.window && (app.points_at(Target::Window(window)) || app.points_at(Target::Title(window)))
    {
        block = block.border_style(Style::new().fg(Color::Gray));
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);
    match window {
        Window::Journal => draw_journal(frame, inner, app),
        Window::Map => draw_map(frame, inner, app, view),
        Window::Ships if app.expanded => draw_fleet(frame, inner, app, view),
        Window::Ships => draw_ships(frame, inner, app, view),
        Window::Telescope => draw_telescope(frame, inner, app, view),
    }
}

fn panel(title: impl Into<String>) -> Block<'static> {
    let title: String = title.into();
    Block::bordered().border_style(BORDER).title(Span::from(format!(" {title} ")).fg(Color::Gray))
}

// --- Журнал ---

fn draw_journal(frame: &mut Frame, inner: Rect, app: &App) {
    let entries = app.game.journal.visible(&app.settings);
    let height = inner.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    for entry in entries[..entries.len() - app.scroll.min(entries.len())].iter().rev() {
        let mut block = entry_lines(entry, inner.width as usize);
        block.append(&mut lines);
        lines = block;
        if lines.len() >= height {
            break;
        }
    }
    let extra = lines.len().saturating_sub(height);
    frame.render_widget(Paragraph::new(lines.split_off(extra)), inner);
}

fn entry_lines(entry: &Entry, width: usize) -> Vec<Line<'static>> {
    let time = format!("{:>3} {} ", day(entry.time), clock(entry.time));
    let source = format!("{}: ", entry.source);
    let color = match entry.tone {
        Tone::Calm => Color::Gray,
        Tone::Good => Color::Green,
        Tone::Bad => Color::Yellow,
        Tone::Deadly => Color::LightRed,
    };
    // Пиратов видно сразу: и имя, и слова красные и жирные.
    let pirates = entry.source == PIRATES;
    let name =
        if pirates { Style::new().fg(color).bold() } else { Style::new().fg(palette::voice(&entry.source)) };
    let words = if pirates { name } else { Style::new().fg(color) };
    let indent = time.chars().count();
    let rows = wrap(&entry.text, width.saturating_sub(indent), source.chars().count());
    rows.into_iter()
        .enumerate()
        .map(|(row, text)| {
            if row == 0 {
                Line::from(vec![
                    time.clone().fg(Color::DarkGray),
                    Span::styled(source.clone(), name),
                    Span::styled(text, words),
                ])
            } else {
                Line::from(vec![" ".repeat(indent).into(), Span::styled(text, words)])
            }
        })
        .collect()
}

/// Делит текст на строки по словам. В первой строке уже занято `used` знаков.
fn wrap(text: &str, width: usize, used: usize) -> Vec<String> {
    let mut rows = vec![String::new()];
    let mut taken = used;
    for word in text.split(' ') {
        let length = word.chars().count();
        let row = rows.last_mut().expect("хотя бы одна строка есть");
        let gap = usize::from(!row.is_empty());
        if taken + gap + length > width && (gap == 1 || taken > 0) {
            rows.push(word.to_string());
            taken = length;
        } else {
            if gap == 1 {
                row.push(' ');
            }
            row.push_str(word);
            taken += gap + length;
        }
    }
    rows
}

// --- Карта ---

/// Переводит место в мире в клетку экрана. Клетка вдвое выше своей ширины. Солнце внизу.
struct Chart {
    area: Rect,
    center: Point,
    /// Метров в одной строке.
    row: i64,
}

impl Chart {
    fn new(area: Rect, center: Point, radius: i64) -> Chart {
        let by_height = 2 * radius / area.height.max(1) as i64;
        let by_width = 4 * radius / area.width.max(1) as i64;
        Chart { area, center, row: by_height.max(by_width).max(1) }
    }

    fn cell(&self, place: Point) -> Option<(u16, u16)> {
        // Округляем до ближайшей клетки: иначе середина карты, где стоит модуль, приходится на границу.
        let cells = |metres: i64, size: i64| (metres + size / 2).div_euclid(size);
        let column = cells(place.x - self.center.x, (self.row / 2).max(1)) + self.area.width as i64 / 2;
        let line = self.area.height as i64 / 2 - cells(place.y - self.center.y, self.row);
        let inside =
            (0..self.area.width as i64).contains(&column) && (0..self.area.height as i64).contains(&line);
        inside.then(|| (self.area.x + column as u16, self.area.y + line as u16))
    }

    /// Объект на карте можно нажать мышью: попасть в соседнюю клетку тоже считается.
    fn touch(&self, app: &App, place: Point, target: Target) {
        if let Some((x, y)) = self.cell(place) {
            let near = Rect::new(x.saturating_sub(1), y, 3, 1);
            zone(app, near.intersection(self.area), target);
        }
    }

    fn put(&self, buffer: &mut Buffer, place: Point, symbol: char, color: Color) {
        if let Some(cell) = self.cell(place).and_then(|cell| buffer.cell_mut(cell)) {
            cell.set_char(symbol).set_fg(color);
        }
    }

    /// Подпись справа от точки через пробел, если там пусто.
    fn label(&self, buffer: &mut Buffer, place: Point, text: &str, color: Color) {
        let Some((x, y)) = self.cell(place) else { return };
        let width = text.chars().count() as u16;
        let free = (x + 1..x + 3 + width)
            .all(|x| x < self.area.right() && buffer.cell((x, y)).is_some_and(|cell| cell.symbol() == " "));
        if free {
            buffer.set_string(x + 2, y, text, Style::new().fg(color));
        }
    }
}

fn draw_map(frame: &mut Frame, inner: Rect, app: &App, view: &View) {
    let home = view.module().place;
    let chart = Chart::new(inner, app.eye.center(home), app.eye.radius());
    let buffer = frame.buffer_mut();

    for ship in &view.ships {
        if let Location::Flying(leg) = &ship.report.location {
            for step in 0..=24 {
                let along = |a: i64, b: i64| a + (b - a) / 24 * step;
                let place = Point::new(along(ship.place.x, leg.to.x), along(ship.place.y, leg.to.y));
                chart.put(buffer, place, '.', Color::DarkGray);
            }
        }
    }
    for rock in &view.rocks {
        chart.put(buffer, rock.place, menu::symbol(rock), menu::rock_color(rock));
        chart.touch(app, rock.place, Target::Rock(rock.chart.rock));
    }
    chart.put(buffer, Point::CERES, 'C', Color::LightMagenta);
    chart.touch(app, Point::CERES, Target::Key(KeyCode::Char('c')));
    for one in &view.neighbours {
        let color = if one.alive { menu::guest_color(view, one.id) } else { Color::DarkGray };
        for place in one.harvesters.iter().filter(|place| place.distance(one.place) > 1000) {
            chart.put(buffer, *place, '‹', color);
        }
        chart.put(buffer, one.place, '&', color);
        chart.touch(app, one.place, Target::Neighbour(one.id));
    }
    for ship in view.ships.iter().rev() {
        match ship.kind {
            ShipKind::Module => {
                chart.put(buffer, ship.place, '@', Color::White);
                chart.touch(app, ship.place, Target::Ship(ship.id));
            }
            ShipKind::Harvester if ship.home => {}
            ShipKind::Harvester => {
                let color = if ship.in_touch { palette::voice(&ship.name) } else { Color::Yellow };
                chart.put(buffer, ship.place, '<', color);
                chart.touch(app, ship.place, Target::Ship(ship.id));
            }
        }
    }
    chart.label(buffer, home, "вы", Color::White);
    chart.label(buffer, Point::CERES, "Церера", Color::LightMagenta);
    // В маленьком окне имена помещаются только на крупном масштабе.
    if app.expanded || app.eye.radius() <= 600_000_000 {
        for ship in view.harvesters().filter(|ship| !ship.home) {
            chart.label(buffer, ship.place, &ship.name, palette::voice(&ship.name));
        }
        for one in &view.neighbours {
            chart.label(buffer, one.place, menu::guest_name(view, one.id), menu::guest_color(view, one.id));
        }
        for one in &view.rocks {
            chart.label(buffer, one.place, &rock(one.chart.rock), Color::DarkGray);
        }
    }
}

// --- Корабли ---

/// Поломки и молчание заметны по цвету. В журнале о молчании не пишут.
fn ship_color(one: &ShipView) -> Color {
    if one.in_touch && one.report.broken.is_empty() { Color::Gray } else { Color::Yellow }
}

fn draw_ships(frame: &mut Frame, inner: Rect, app: &App, view: &View) {
    for (row, one) in inner.rows().zip(&view.ships) {
        zone(app, row, Target::Ship(one.id));
    }
    let line = |one: &ShipView| {
        let mut state = menu::doing(view, one);
        if !one.in_touch && state.chars().count() + 8 > inner.width as usize {
            // Сколько он молчит, видно в раскрытом окне.
            state = format!("молчит {}", menu::silence(view, one));
        }
        let row = vec![format!("{:<8}", ship(one)).fg(palette::voice(ship(one))), state.fg(ship_color(one))];
        let hovered = app.points_at(Target::Ship(one.id));
        if hovered { Line::from(row).style(palette::HOVER) } else { Line::from(row) }
    };
    let lines: Vec<Line> = view.ships.iter().map(line).collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

/// Раскрытое окно: слева все корабли, по три строки на каждый, справа выбранный.
fn draw_fleet(frame: &mut Frame, inner: Rect, app: &App, view: &View) {
    let (width, height) = Size::Big.cells();
    let [list, side] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(width)]).spacing(1).areas(inner);
    let mut lines = Vec::new();
    let mut chosen = 0;
    let mut places = Vec::new();
    for (index, one) in view.ships.iter().enumerate() {
        let mark = if index == app.ship { "►" } else { " " };
        let mut rows = vec![Line::from(vec![
            mark.fg(Color::White),
            format!("{:<8}", ship(one)).fg(palette::voice(ship(one))),
            menu::doing(view, one).fg(ship_color(one)),
        ])];
        let mut details = format!("заряд {}%", menu::charge_percent(one));
        if one.kind == ShipKind::Harvester {
            details += &format!(", в трюме {}", menu::cargo(one));
        }
        for part in &one.report.broken {
            details += &format!(", сломан узел: {}", node(*part));
        }
        let order =
            menu::task(one).map_or("приказов нет".into(), |task| format!("приказ: {task}"));
        for text in [details, order] {
            for row in wrap(&text, list.width as usize - 2, 0) {
                rows.push(Line::from(format!("  {row}").fg(Color::Gray)));
            }
        }
        places.push((lines.len(), rows.len(), one.id));
        lines.append(&mut rows);
        if index == app.ship {
            chosen = lines.len();
        }
    }
    // Выбранный корабль виден целиком, даже если весь список не помещается.
    let skip = chosen.saturating_sub(list.height as usize) as u16;
    for (first, count, id) in places {
        for line in (first..first + count).filter_map(|line| line.checked_sub(skip as usize)) {
            if line < list.height as usize {
                zone(app, Rect { y: list.y + line as u16, height: 1, ..list }, Target::Ship(id));
            }
        }
    }
    frame.render_widget(Paragraph::new(lines).scroll((skip, 0)), list);

    let Some(one) = view.ships.get(app.ship) else { return };
    let [picture, text] = Layout::vertical([Constraint::Length(height + 1), Constraint::Fill(1)]).areas(side);
    portrait::draw(frame.buffer_mut(), picture, Size::Big, view, one, app.clock);
    let lines = [portrait::caption(view, one), portrait::load(one)].map(Line::from).to_vec();
    frame.render_widget(Paragraph::new(lines).fg(Color::Gray).centered(), text);
}

// --- Телескоп ---

fn draw_telescope(frame: &mut Frame, inner: Rect, app: &App, view: &View) {
    let width = if app.expanded { 32 } else { 22 };
    let [sky, data] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(width)]).spacing(1).areas(inner);
    let mut lines = Vec::new();
    if let Some(watch) = &view.base.telescope {
        let band = match watch.look {
            Look::Visible(_) | Look::Survey | Look::Body(_) => "видимый",
            Look::Spectrum(_) => "спектр",
            Look::Thermal(_) => "тепловой",
        };
        lines.push(Line::from(format!("Диапазон: {band}")));
        lines.push(Line::from(format!("Цель: {}", menu::look(view, watch.look))));
        lines.push(Line::from(format!("Ещё: {}", duration(watch.left))));
        if app.expanded {
            lines.push(Line::default());
        }
    }
    match app.sky.aimed(view) {
        None => lines.push(Line::from("В прицеле пусто")),
        Some(thing) => {
            let away = thing.distance.map_or(String::new(), |away| format!(", {}", distance(away)));
            lines.push(Line::from(vec![thing.name.fg(Color::White), away.into()]));
            // О Церере, на которую телескоп смотрит сам, это не говорим: там T открывает список.
            if let Some(body) = thing.body.filter(|_| app.sky.is_turned()) {
                let hidden = planets::sight(view, body).is_some_and(|sight| sight.is_hidden());
                lines.push(Line::from(
                    if hidden { "рядом Солнце" } else { "T – рассмотреть" }.fg(Color::DarkGray),
                ));
            }
            if let Some(one) = thing.rock.and_then(|id| view.rock(id)) {
                lines.push(Line::from(rock_kind(one.chart.kind)));
                lines.push(Line::from(format!("видели {}", menu::seen(view, one))));
                lines.push(Line::from("T – изучить".fg(Color::DarkGray)));
            }
        }
    }
    if view.base.telescope.is_none() && lines.len() < 2 {
        lines.push(Line::from("T – навести".fg(Color::DarkGray)));
    }
    zone(app, data, Target::Key(KeyCode::Char('t')));
    let mut text = Buffer::empty(data);
    Paragraph::new(lines).fg(Color::Gray).wrap(Wrap { trim: true }).render(data, &mut text);
    // В раскрытом окне небо во всю ширину, текст лежит поверх него. В маленьком текст закрыл бы половину неба.
    let sky = if app.expanded { inner } else { sky };
    let covered = strips(&text);
    // На мелком увеличении подписи сливаются.
    let names = app.expanded && app.sky.field() <= 180.0;
    let buffer = frame.buffer_mut();
    sky::draw(buffer, sky, &app.sky, view, names, &covered);
    for (y, from, to) in covered {
        for x in from.max(sky.left())..=to.min(inner.right() - 1) {
            // Вокруг слов по пустой клетке, чтобы звёзды к ним не прилипали.
            buffer[(x, y)] = text.cell((x, y)).cloned().unwrap_or_default();
        }
    }
}

/// Где в буфере есть текст: каждая непустая строка и по клетке с обеих сторон от неё.
fn strips(text: &Buffer) -> Vec<sky::Strip> {
    let area = text.area;
    let rows = area.rows().filter_map(|row| {
        let last = (row.left()..row.right()).rev().find(|x| text[(*x, row.y)].symbol() != " ")?;
        Some((row.y, row.left().saturating_sub(1), last + 1))
    });
    rows.collect()
}

// --- Шапка и подсказки ---

/// Столько суток дыхания – полная шкала. Если больше, волноваться не о чем.
const BREATH_SCALE: i64 = 60;
/// Столько горючего – полная шкала: на рейс с грузом нужно около 20 т.
const FUEL_SCALE: i64 = 40;

/// Главное, от чего зависит жизнь. Видно всегда, что бы ни было открыто.
fn draw_header(frame: &mut Frame, area: Rect, app: &App, view: &View) {
    let [upper, lower] = Layout::vertical([Constraint::Length(1); 2]).areas(area);
    let speed =
        if app.game.paused { "пауза".to_string() } else { format!("×{}", SPEEDS[app.game.speed]) };
    let left = (PENSION - view.money + view.debt).max(0);
    let have = money(view.money).fg(palette::MONEY).bold();
    let savings = if left == 0 {
        vec!["Накоплено ".fg(Color::Gray), have, ", на пенсию хватит ".fg(Color::Green)]
    } else {
        vec!["Накоплено ".fg(Color::Gray), have, format!(", до пенсии {} ", money(left)).fg(Color::Gray)]
    };
    // Щелчок по скорости делает время быстрее, а по часам – останавливает его.
    let speed_place = Rect { width: 7, ..upper };
    let clock_place = Rect { x: upper.x + 7, width: 20, ..upper };
    let faster = b"12345"[(app.game.speed + 1) % SPEEDS.len()] as char;
    let speed_key = if app.game.paused { KeyCode::Char(' ') } else { KeyCode::Char(faster) };
    zone(app, speed_place, Target::Key(speed_key));
    zone(app, clock_place, Target::Key(KeyCode::Char(' ')));
    let color = if app.game.paused { Color::White } else { palette::SPEED[app.game.speed] };
    let time = Line::from(vec![
        format!(" {speed:<6}").fg(color).add_modifier(Modifier::BOLD),
        format!("Сутки {}, {}", day(view.time), clock(view.time)).fg(Color::Gray),
    ]);
    frame.render_widget(time, upper);
    frame.render_widget(Line::from(savings).right_aligned(), upper);

    let breath =
        if view.breath_days > 999 { ">999 сут".into() } else { format!("{} сут", view.breath_days) };
    let mut spans = gauge("Кислород", palette::OXYGEN, view.breath_days, BREATH_SCALE, breath, [10, 30]);
    let charge = menu::charge_percent(view.module());
    spans.extend(gauge("Заряд", palette::CHARGE, charge, 100, format!("{charge}%"), [20, 50]));
    // Пока хоть кто-нибудь летает на метане, важнее всего горючее. Без него жить можно, поэтому красным оно не бывает.
    let methane = view.ships.iter().any(|ship| !ship.drive.burns_water());
    let (name, drive, low) =
        if methane { ("Горючее", Drive::Methane, 10) } else { ("Вода", Drive::Ion, 3) };
    let fuel = world::fuel_in(drive, &view.module().report.hold);
    spans.extend(gauge(name, palette::FUEL, fuel.whole_kg() / 1000, FUEL_SCALE, mass(fuel), [0, low]));
    frame.render_widget(Line::from(spans), lower);
    let (text, color) = fleet_state(view);
    frame.render_widget(Line::from(format!("{text} ").fg(color)).right_aligned(), lower);
}

/// Показатель со шкалой. Ниже первого порога он красный и вывернут наизнанку: заметно и без цвета.
fn gauge(
    name: &str,
    color: Color,
    value: i64,
    full: i64,
    text: String,
    [deadly, bad]: [i64; 2],
) -> Vec<Span<'static>> {
    const CELLS: i64 = 6;
    let style = match value {
        _ if value < deadly => Style::new().fg(Color::LightRed).add_modifier(Modifier::REVERSED),
        _ if value < bad => Style::new().fg(Color::Yellow),
        _ => Style::new().fg(Color::Gray),
    };
    // Пока хоть что-то есть, шкала не пустая.
    let filled = (value * CELLS + full - 1).div_euclid(full).clamp(0, CELLS) as usize;
    vec![
        Span::raw(" "),
        Span::styled(format!("{name} "), style),
        "█".repeat(filled).fg(if value < bad { style.fg.unwrap_or_default() } else { color }),
        "░".repeat(CELLS as usize - filled).fg(Color::DarkGray),
        Span::styled(format!(" {text}"), style),
        Span::raw(" "),
    ]
}

/// Все ли корабли в порядке, коротко.
fn fleet_state(view: &View) -> (String, Color) {
    if view.raid.as_ref().is_some_and(|raid| !matches!(raid.phase, RaidPhase::Leaving { .. })) {
        return ("НАПАДЕНИЕ".into(), Color::LightRed);
    }
    let silent = view.ships.iter().filter(|one| !one.in_touch).count();
    let broken = view.ships.iter().filter(|one| one.in_touch && !one.report.broken.is_empty()).count();
    match (silent, broken) {
        (0, 0) => ("Все целы".into(), Color::Green),
        (0, _) => (format!("Сломано {broken}"), Color::Yellow),
        (_, 0) => (format!("Молчит {silent}"), Color::Yellow),
        _ => (format!("Беда у {}", silent + broken), Color::Yellow),
    }
}

/// Нижняя строка: ответ на последнее действие, а без него – какие клавиши работают.
fn draw_hints(frame: &mut Frame, area: Rect, app: &App) {
    if let Some(toast) = app.toast() {
        frame.render_widget(Line::from(format!(" {toast}")).fg(Color::LightYellow), area);
        return;
    }
    if let Some(raid) = app.game.view().raid
        && app.menus.is_empty()
        && !matches!(raid.phase, RaidPhase::Leaving { .. })
    {
        let away = match raid.phase {
            RaidPhase::Boarding { .. } => "Пираты режут люк!".into(),
            RaidPhase::Coasting => format!("Без позывных, до него {}!", distance(raid.distance)),
            _ => format!("Пираты, до них {}!", distance(raid.distance)),
        };
        let text = format!(" {away}  B защита  R радар  Пробел пауза  1-5 время").fg(Color::LightRed);
        frame.render_widget(Line::from(text), area);
        return;
    }
    let mut place = Rect { x: area.x + 1, width: 0, ..area };
    let mut spans = vec![Span::raw(" ")];
    for (key, text, code) in hints(app) {
        // У некоторых клавиш пояснения нет.
        let text = if text.is_empty() { String::new() } else { format!(" {text}") };
        place.width = (key.chars().count() + text.chars().count()) as u16;
        if let Some(code) = code {
            zone(app, place.intersection(area), Target::Key(code));
        }
        let hovered = code.is_some_and(|code| app.points_at(Target::Key(code)));
        spans.extend(palette::hint(key, &text, hovered));
        spans.push(" ".into());
        place.x += place.width + 1;
    }
    frame.render_widget(Line::from(spans), area);
}

/// Клавиши, которые сейчас работают: подпись, пояснение и то, что нажмёт мышь.
fn hints(app: &App) -> Vec<(&'static str, &'static str, Option<KeyCode>)> {
    let fold = if app.expanded { "свернуть" } else { "раскрыть" };
    let key = |letter| Some(KeyCode::Char(letter));
    let (pause, speed) = (("Пробел", "пауза", key(' ')), ("1-5", "время", None));
    let (window, help) = (("Tab", "окно", Some(KeyCode::Tab)), ("?", "помощь", key('?')));
    let (enter, quit) = (Some(KeyCode::Enter), ("Q", "", key('q')));
    if app.notice().is_some() {
        return vec![
            ("Enter", "хорошо", enter),
            ("←→", "выбрать кнопку", Some(KeyCode::Right)),
            pause,
            speed,
        ];
    }
    if !app.menus.is_empty() {
        let back = ("Esc", "назад", Some(KeyCode::Esc));
        return vec![("↑↓", "выбрать", Some(KeyCode::Down)), ("Enter", "дальше", enter), back, pause, speed];
    }
    let close = ("Esc", "закрыть", Some(KeyCode::Esc));
    if app.picture.is_some() {
        return vec![close, ("T", "телескоп", key('t')), ("S", "приказы кораблям", key('s')), speed, pause];
    }
    if app.radar.open {
        return vec![("+", "ближе", key('+')), ("-", "дальше", key('-')), close, speed, pause, help, quit];
    }
    let (closer, farther) = (("+", "", key('+')), ("-", "масштаб", key('-')));
    let center = key('0');
    match app.window {
        // О настройках напоминает рамка журнала.
        Window::Journal => vec![
            ("S", "корабли", key('s')),
            ("M", "модуль", key('m')),
            ("N", "соседи", key('n')),
            ("C", "Церера", key('c')),
            ("T", "телескоп", key('t')),
            ("R", "радар", key('r')),
            ("B", "защита", key('b')),
            ("1-5", "", None),
            ("Tab", "", Some(KeyCode::Tab)),
            ("?", "", key('?')),
            quit,
        ],
        Window::Map => vec![
            ("←↑↓→", "двигать", None),
            closer,
            farther,
            ("0", "к модулю", center),
            ("Enter", fold, enter),
            window,
            help,
        ],
        Window::Ships if app.expanded => vec![
            ("↑↓", "выбрать корабль", Some(KeyCode::Down)),
            ("S", "приказы ему", key('s')),
            ("Enter", fold, enter),
            window,
            help,
            quit,
        ],
        Window::Ships => {
            vec![("S", "приказы кораблям", key('s')), ("Enter", fold, enter), window, speed, help, quit]
        }
        Window::Telescope => vec![
            ("←↑↓→", "повернуть", None),
            closer,
            farther,
            ("0", "к цели", center),
            ("T", "навести", key('t')),
            ("Enter", fold, enter),
            ("Tab", "", Some(KeyCode::Tab)),
        ],
    }
}

// --- Окно о важном ---

fn draw_notice(frame: &mut Frame, area: Rect, app: &App, notice: &Notice) {
    let color = match notice.mood {
        Mood::Bad => Color::Indexed(210),
        Mood::Good => Color::Indexed(120),
        Mood::Mixed => Color::Indexed(222),
        Mood::Question => Color::Indexed(117),
    };
    let width = 60;
    let mut lines = vec![Line::default()];
    for (source, text) in &notice.lines {
        let source = if source.is_empty() { String::new() } else { format!("{source}: ") };
        for (row, text) in wrap(text, width as usize - 6, source.chars().count()).into_iter().enumerate() {
            let name = if row == 0 { source.clone() } else { String::new() };
            let voice = palette::voice(source.trim_end_matches(": "));
            lines.push(Line::from(vec!["  ".into(), name.fg(voice), text.fg(Color::Gray)]));
        }
    }
    if notice.more > 0 {
        lines.push(Line::from(format!("  И ещё {}, всё есть в журнале.", notice.more).fg(Color::DarkGray)));
    }
    lines.push(Line::default());
    let height = (lines.len() as u16 + 3).min(area.height);
    let popup =
        Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height };
    zone(app, area, Target::Nothing);
    Clear.render(popup, frame.buffer_mut());
    let title = Span::from(format!(" {} ", notice.title())).fg(color).bold();
    let block = Block::bordered().border_style(Style::new().fg(Color::Gray)).title(title);
    frame.render_widget(Paragraph::new(lines).block(block), popup);

    // Выбранная кнопка видна и без цвета: она в скобках.
    let labels: Vec<String> = notice
        .buttons
        .iter()
        .enumerate()
        .map(|(index, button)| {
            let (left, right) = if index == notice.selected { ("[", "]") } else { (" ", " ") };
            format!("{left} {} {right}", button.label)
        })
        .collect();
    let whole: usize = labels.iter().map(|label| label.chars().count() + 2).sum::<usize>() - 2;
    let mut place =
        Rect { x: popup.x + (width - whole as u16) / 2, y: popup.bottom() - 2, width: 0, height: 1 };
    for (index, label) in labels.into_iter().enumerate() {
        place.width = label.chars().count() as u16;
        zone(app, place, Target::Button(index));
        let style = match index == notice.selected || app.points_at(Target::Button(index)) {
            // Не `Black`: жирный чёрный терминал рисует серым.
            true => Style::new().fg(Color::Indexed(16)).bg(color).bold(),
            false => palette::HOVER,
        };
        frame.render_widget(Span::styled(label, style), place);
        place.x += place.width + 2;
    }
}

// --- Меню ---

/// Столько пунктов меню должно быть видно сразу, чтобы рядом с ними поместился ещё и рисунок.
const MENU_ROWS: usize = 8;

/// Заголовок раздела: прибор, шкала, если он занят, и что он делает.
fn section_line(section: &Section, width: usize) -> Line<'static> {
    const CELLS: usize = 10;
    let mut spans = vec!["── ".fg(Color::DarkGray), section.title.fg(Color::Cyan).bold(), " ".into()];
    if let Some(done) = section.done {
        let filled = (done.clamp(0, 100) as usize * CELLS).div_ceil(100);
        spans.push(" ".into());
        spans.push("█".repeat(filled).fg(section.color));
        spans.push("░".repeat(CELLS - filled).fg(Color::DarkGray));
    }
    if !section.state.is_empty() {
        spans.push(format!(" {} ", section.state).fg(section.color));
    }
    let taken: usize = spans.iter().map(|span| span.content.chars().count()).sum();
    spans.push("─".repeat((width + 2).saturating_sub(taken)).fg(Color::DarkGray));
    Line::from(spans)
}

fn draw_menu(frame: &mut Frame, area: Rect, app: &App) {
    let Some((page, selected)) = app.menus.last() else { return };
    let menu = menu::build(page, &app.game, &app.settings);
    let width = 76.min(area.width);
    let inner_width = width as usize - 4;
    let wrapped = |width| -> Vec<String> { menu.text.iter().flat_map(|line| wrap(line, width, 0)).collect() };
    let most = area.height as usize - 2;
    let view = &app.game.view();
    let (picture_width, picture_height) = Size::Small.cells();
    let mut text = wrapped(inner_width);
    let mut picture = None;
    if let Some(one) = menu.ship.and_then(|id| view.ship(id)) {
        // Рисунок стоит справа от пояснений. Не помещается вместе с пунктами – обойдёмся без него.
        let mut narrow = wrapped(inner_width - picture_width as usize - 1);
        narrow.resize(narrow.len().max(picture_height as usize), String::new());
        if narrow.len() + 1 + menu.items.len().min(MENU_ROWS) <= most {
            (text, picture) = (narrow, Some(one));
        }
    }
    let selected = (*selected).min(menu.items.len().saturating_sub(1));
    let mut list: Vec<Line> = Vec::new();
    // Какому пункту принадлежит каждая строка.
    let mut owners: Vec<Option<usize>> = Vec::new();
    let mut current = 0;
    for (index, item) in menu.items.iter().enumerate() {
        if let Some(section) = &item.section {
            list.push(section_line(section, inner_width));
            for row in section.note.iter().flat_map(|note| wrap(note, inner_width, 0)) {
                list.push(Line::from(format!(" {row}").fg(Color::Gray)));
            }
        }
        owners.resize(list.len(), None);
        owners.push(Some(index));
        let label = format!(" {:<inner_width$} ", item.label);
        if index == selected {
            // Первый пункт виден вместе с заголовком.
            current = if index == 0 { 0 } else { list.len() };
            list.push(Line::from(Span::styled(label, palette::SELECTED)));
        } else if app.points_at(Target::Item(index)) {
            list.push(Line::from(Span::styled(label, palette::HOVER)));
        } else {
            list.push(Line::from(palette::tint(&label, Style::new())));
        }
    }
    // Заголовок отделяет пункты и без пустой строки.
    let headed = menu.items.first().is_some_and(|item| item.section.is_some());
    let gap = usize::from(!text.is_empty() && !menu.items.is_empty() && !headed);
    let rows = list.len().min(most.saturating_sub(text.len() + gap));
    let height = (text.len() + gap + rows + 2).min(area.height as usize) as u16;
    let popup =
        Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height };
    // Выбранная строка по возможности посередине.
    let first = current.saturating_sub(rows / 2).min(list.len() - rows);
    let hidden = rows < list.len();
    let mut lines: Vec<Line> =
        text.into_iter().map(|line| Line::from(palette::tint(&format!(" {line}"), Style::new()))).collect();
    lines.extend((0..gap).map(|_| Line::default()));
    // Мимо меню – то же, что Esc.
    zone(app, area, Target::Key(KeyCode::Esc));
    zone(app, popup, Target::Nothing);
    for (row, owner) in owners.iter().skip(first).take(rows).enumerate() {
        let y = popup.y + 1 + (lines.len() + row) as u16;
        if let Some(index) = owner {
            zone(app, Rect { x: popup.x + 1, y, width: width - 2, height: 1 }, Target::Item(*index));
        }
    }
    lines.extend(list.into_iter().skip(first).take(rows));
    let mut block = panel(menu.title).border_style(Style::new().fg(Color::Gray));
    if hidden {
        block = block
            .title_bottom(Line::from(format!(" {} из {} ", selected + 1, menu.items.len())).right_aligned());
    }
    Clear.render(popup, frame.buffer_mut());
    frame.render_widget(Paragraph::new(lines).block(block), popup);
    if let Some(one) = picture {
        let place = Rect::new(popup.right() - picture_width - 2, popup.y + 1, picture_width, picture_height);
        portrait::draw(frame.buffer_mut(), place, Size::Small, view, one, app.clock);
    }
}

// --- Конец ---

fn draw_end(frame: &mut Frame, area: Rect, app: &App, view: &View) {
    let place = match view.module().report.location {
        Location::At(Place::Rock(id)) => format!("у астероида {}", rock(id)),
        Location::At(Place::Ceres) => "на Церере, что особенно обидно".into(),
        Location::At(Place::Void(_)) => "в пустоте".into(),
        Location::Flying(_) => "в пути".into(),
    };
    let (cause, after) = if view.killed {
        ("Пираты вошли в модуль", "Соседи прилетят через неделю и поделят то, что осталось.")
    } else {
        ("Кислород кончился", "Соседи прилетят через неделю и поделят никель.")
    };
    let lines = vec![
        Line::from(cause.fg(Color::LightRed)),
        Line::default(),
        Line::from(format!("Старатель прожил в Поясе {} и умер {place}.", duration(view.time))),
        Line::from(format!("На пенсию накоплено {} из {}.", money(view.money), money(PENSION))),
        Line::from(after),
        Line::default(),
        Line::from("Сохранение стёрто."),
        Line::default(),
        Line::from("Enter – начать заново, Q – выйти".fg(Color::DarkGray)),
    ];
    let height = lines.len() as u16;
    let middle = Rect { y: area.y + (area.height - height) / 2, height, ..area };
    zone(app, Rect { y: middle.bottom() - 1, height: 1, ..middle }, Target::Key(KeyCode::Enter));
    frame.render_widget(Paragraph::new(lines).centered(), middle);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use ratatui::{Terminal, backend::TestBackend};

    fn rendered(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal.backend().to_string()
    }

    fn app() -> App {
        App::new(Game::new(812))
    }

    /// Печатает экран после этих клавиш, для разработки: `>` – Enter, `<` – Esc, `|` – Tab, `^v` – стрелки,
    /// `~` – секунда настоящего времени, `#` – нападение через два часа, `!` – изучить следующий камень и открыть его снимок.
    /// `KEYS='r+~' SIZE=80x24 SEED=812 cargo test -p asteroid-harvest print_screen -- --ignored --nocapture`
    /// С `SAVE=файл` ещё и записывает партию, которая получилась, с `WINDOWS=no` окна о важном не открываются.
    #[test]
    #[ignore = "ничего не проверяет, только печатает экран"]
    fn print_screen() {
        let from = |name: &str, or: &str| std::env::var(name).unwrap_or(or.into());
        let (keys, size, seed) = (from("KEYS", ""), from("SIZE", "80x24"), from("SEED", "812"));
        let mut app = App::new(Game::new(seed.parse().unwrap()));
        app.settings.windows = from("WINDOWS", "yes") == "yes";
        for key in keys.chars() {
            let code = match key {
                '~' => {
                    (0..20).for_each(|_| app.advance(std::time::Duration::from_millis(50)));
                    continue;
                }
                // Снимок следующего камня с известным составом, будто его уже изучили.
                '!' => {
                    let rocks = app.game.view().rocks;
                    let next = match app.picture {
                        Some(Picture::Rock(now)) => {
                            rocks.iter().position(|one| one.chart.rock == now).unwrap() + 1
                        }
                        _ => 1,
                    };
                    let rock = rocks[next].chart.rock;
                    app.game.execute(world::Command::Observe(Look::Spectrum(rock))).ok();
                    app.game.speed = 4;
                    (0..200).for_each(|_| app.advance(std::time::Duration::from_millis(50)));
                    app.picture = Some(Picture::Rock(rock));
                    continue;
                }
                // Учебная тревога: пираты будут через два часа.
                '#' => {
                    app.game.world.rehearse_raid(crate::game::ME, 2 * world::HOUR);
                    continue;
                }
                '>' => KeyCode::Enter,
                '<' => KeyCode::Esc,
                '|' => KeyCode::Tab,
                '^' => KeyCode::Up,
                'v' => KeyCode::Down,
                other => KeyCode::Char(other),
            };
            app.press(code);
        }
        // Партию можно записать и открыть в самой игре: так готовят снимки для документов.
        if let Ok(path) = std::env::var("SAVE") {
            crate::save::store(std::path::Path::new(&path), &app.game).unwrap();
        }
        let (width, height) = size.split_once('x').unwrap();
        println!("{}", rendered(&app, width.parse().unwrap(), height.parse().unwrap()));
    }

    #[test]
    fn small_terminal_asks_to_grow() {
        let text = rendered(&app(), 79, 24);
        assert!(text.contains("80×24"), "{text}");
    }

    #[test]
    fn smallest_screen_shows_everything() {
        let text = rendered(&app(), 80, 24);
        for part in
            ["Журнал", "Карта", "Телескоп", "Корабли", "YOLO812", "до пенсии", "Кислород", "R радар", "@"]
        {
            assert!(text.contains(part), "нет «{part}»:\n{text}");
        }
    }

    /// Две верхние строки экрана.
    fn header(app: &App) -> String {
        rendered(app, 80, 24).lines().take(2).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn header_is_always_on_top() {
        let mut app = app();
        for key in ['s', 'q', 'r', 'r', 'o'] {
            app.press(KeyCode::Char(key));
            let text = header(&app);
            for part in
                ["×1", "Сутки 1", "Кислород", ">999 сут", "Заряд", "100%", "Горючее", "40 т", "Все целы"]
            {
                assert!(text.contains(part), "нет «{part}»:\n{text}");
            }
        }
        app.game = silent_game();
        assert!(header(&app).contains("Молчит 1"), "{}", header(&app));
    }

    #[test]
    fn low_oxygen_is_visible_without_colour() {
        let low = |value| gauge("Кислород", palette::OXYGEN, value, BREATH_SCALE, String::new(), [10, 30]);
        assert!(low(9)[1].style.add_modifier.contains(Modifier::REVERSED));
        assert!(!low(10)[1].style.add_modifier.contains(Modifier::REVERSED));
        assert_eq!(
            (low(1)[2].content.len() / 3, low(0)[2].content.len(), low(999)[2].content.len() / 3),
            (1, 0, 6)
        );
    }

    #[test]
    fn radar_covers_the_other_windows() {
        let mut app = app();
        app.press(KeyCode::Char('r'));
        let text = rendered(&app, 80, 24);
        for part in ["Радар, до 200 км", "YOLO812: рядом", "Больше никого", "@"] {
            assert!(text.contains(part), "нет «{part}»:\n{text}");
        }
        assert!(!text.contains("Журнал"));
    }

    #[test]
    fn help_fits_the_smallest_screen() {
        for topic in 0..menu::HELP.len() {
            let mut app = app();
            app.menus.push((menu::Page::HelpAbout(topic), 0));
            let text = rendered(&app, 80, 24);
            assert!(text.contains("Понятно"), "{text}");
        }
    }

    #[test]
    fn a_metre_does_not_move_anything_on_the_map() {
        let center = Point::km(1_000_000, -300_000);
        let chart = Chart::new(Rect::new(0, 0, 28, 11), center, 1_200_000_000);
        for (x, y) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            assert_eq!(chart.cell(Point::new(center.x + x, center.y + y)), chart.cell(center));
        }
    }

    #[test]
    fn neighbouring_windows_are_aligned() {
        for (width, height) in [(80, 24), (149, 37)] {
            let text = rendered(&app(), width, height);
            for (left, right) in [("Журнал", "Карта"), ("Телескоп", "Корабли")] {
                assert!(text.lines().any(|row| row.contains(left) && row.contains(right)), "{text}");
            }
        }
    }

    #[test]
    fn long_menus_scroll_to_the_selected_line() {
        let mut app = app();
        app.press(KeyCode::Char('t'));
        app.press(KeyCode::Up);
        let text = rendered(&app, 80, 24);
        assert!(text.contains("53 из 53"), "{text}");
    }

    #[test]
    fn random_keys_never_break_the_game() {
        use std::time::Duration;
        let keys = [
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::PageDown,
            KeyCode::Up,
            KeyCode::Enter,
            KeyCode::Enter,
            KeyCode::Enter,
            KeyCode::Enter,
            KeyCode::Esc,
            KeyCode::Char('s'),
            KeyCode::Char('m'),
            KeyCode::Char('c'),
            KeyCode::Char('t'),
            KeyCode::Char('r'),
            KeyCode::Tab,
            KeyCode::Left,
            KeyCode::Char('+'),
            KeyCode::Char('-'),
            KeyCode::PageUp,
        ];
        for seed in 0..3 {
            let mut app = App::new(Game::new(seed));
            app.game.speed = 4;
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            for step in 0..4000 {
                let roll = sky::scramble(seed * 1_000_003 + step, 77);
                app.press(keys[(roll % keys.len() as u64) as usize]);
                app.advance(Duration::from_millis(500));
                terminal.draw(|frame| draw(frame, &app)).unwrap();
                // Мир после любого вмешательства сохраняется и читается.
                if step % 2000 == 0 {
                    let text = serde_json::to_string(&app.game).unwrap();
                    assert_eq!(serde_json::from_str::<Game>(&text).unwrap().world, app.game.world);
                }
            }
        }
    }

    #[test]
    fn rock_list_tells_when_the_rock_was_seen() {
        let mut app = app();
        app.press(KeyCode::Char('t'));
        let text = rendered(&app, 80, 24);
        assert!(text.contains("дом   сейчас") && text.contains("сут назад"), "{text}");
    }

    #[test]
    fn every_window_expands() {
        let mut app = app();
        app.press(KeyCode::Enter);
        for (title, inside) in [
            ("Журнал", "Готов копать"),
            ("Карта", "Церера"),
            ("Корабли", "приказов нет"),
            ("Телескоп", "[C] Церера"),
        ] {
            let text = rendered(&app, 80, 24);
            assert!(text.contains(title) && text.contains(inside), "{title}:\n{text}");
            let others = ["Журнал", "Карта", "Корабли", "Телескоп"]
                .iter()
                .filter(|name| text.contains(&format!(" {name}")))
                .count();
            assert_eq!(others, 1, "{text}");
            app.press(KeyCode::Tab);
        }
    }

    #[test]
    fn stars_shine_around_the_telescope_caption() {
        let mut app = app();
        app.window = Window::Telescope;
        app.expanded = true;
        let text = rendered(&app, 120, 40);
        // Без рамки окна и кавычек, в которых тест печатает строки.
        let rows: Vec<Vec<char>> = text.lines().map(|line| line.chars().collect()).collect();
        let caption =
            rows.iter().position(|row| row.iter().collect::<String>().contains("T – навести")).unwrap();
        assert!(rows[caption - 1].iter().collect::<String>().contains(" Церера, 1 млн км "), "{text}");
        let stars = |rows: &[Vec<char>]| {
            rows.iter().flat_map(|row| &row[90..118]).filter(|symbol| "*.'".contains(**symbol)).count()
        };
        assert!(stars(&rows[caption + 1..38]) > 20, "{text}");
    }

    #[test]
    fn silent_ship_is_marked_as_probably_broken() {
        let mut app = app();
        app.game = silent_game();
        assert!(rendered(&app, 80, 24).contains("YOLO812 молчит (сломан?)"));
        app.window = Window::Ships;
        app.expanded = true;
        let text = rendered(&app, 80, 24);
        assert!(text.contains("сут (сломан?)"), "{text}");
    }

    /// Партия, в которой комбайн улетел и у него сломался передатчик.
    fn silent_game() -> Game {
        use world::{Command, DAY, Destination, HOUR, Order};
        for seed in 0..200 {
            let mut game = Game::new(seed);
            // Без соседей мир считается вчетверо быстрее.
            game.world = world::World::new(seed);
            let ship = game.view().ships[1].id;
            let order = Order::Fly { to: Destination::Ceres };
            game.execute(Command::Order { ship, order, repeat: false, drive: None }).unwrap();
            for _ in 0..200 * DAY / HOUR {
                for _ in 0..HOUR {
                    game.world.tick();
                }
                game.world.take_events();
                let view = game.view();
                let lost = &view.ships[1];
                if !view.radio || !view.alive {
                    break;
                }
                if !lost.in_touch && view.time - lost.report.time > 12 * DAY {
                    return game;
                }
            }
        }
        panic!("ни у кого не сломался передатчик");
    }

    #[test]
    fn ship_is_drawn_in_its_menu_and_in_the_expanded_window() {
        let mut app = app();
        for keys in [vec!['s'], vec!['m']] {
            keys.into_iter().for_each(|key| {
                app.press(KeyCode::Char(key));
            });
            if app.menus.len() == 1 && app.menus[0].0 == menu::Page::Ships {
                app.press(KeyCode::Enter);
            }
            let text = rendered(&app, 80, 24);
            assert!(text.contains("▒▒▒▒▒▒▒▒▒") && text.contains("Лететь"), "{text}");
            app.menus.clear();
        }
        app.window = Window::Ships;
        app.expanded = true;
        app.press(KeyCode::Down);
        let text = rendered(&app, 80, 24);
        for part in ["►YOLO812", "══YOLO812══", "якорями", "баки 0 кг из 50 т"] {
            assert!(text.contains(part), "нет «{part}»:\n{text}");
        }
    }

    #[test]
    fn raid_is_seen_from_every_window_and_fits_the_smallest_screen() {
        let mut app = app();
        app.game.world.rehearse_raid(crate::game::ME, 2 * world::HOUR);
        app.game.speed = 3;
        app.advance(std::time::Duration::from_secs(9));
        assert!(rendered(&app, 80, 24).contains("Время замедлено до ×60"));
        app.advance(std::time::Duration::from_secs(5));
        let text = rendered(&app, 80, 24);
        assert!(
            text.contains("НАПАДЕНИЕ") && text.contains("B защита  R радар  Пробел пауза  1-5 время"),
            "{text}"
        );
        app.press(KeyCode::Char('r'));
        assert!(rendered(&app, 80, 24).contains("Пираты: "));
        app.press(KeyCode::Char('b'));
        let text = rendered(&app, 80, 24);
        for part in
            ["Пираты тормозят", "Разрешить огонь", "Залп лазером", "Отдать груз", "Без меня: стрелять"]
        {
            assert!(text.contains(part), "нет «{part}»:\n{text}");
        }
    }

    #[test]
    fn module_menu_shows_its_devices_on_the_smallest_screen() {
        let mut app = app();
        app.game.execute(world::Command::Print(world::Node::Transmitter)).unwrap();
        app.press(KeyCode::Char('m'));
        let text = rendered(&app, 80, 24);
        for part in [
            "── Переработчик  выключен ──",
            "── 3D-принтер  ░░░░░░░░░░ печатает передатчик, ещё 4 сут",
            "Запчасти: нет",
        ] {
            assert!(text.contains(part), "нет «{part}»:\n{text}");
        }
        // До последнего пункта можно дойти.
        for _ in 0..9 {
            app.press(KeyCode::Down);
        }
        assert!(rendered(&app, 80, 24).contains("Защита от пиратов"));
    }

    #[test]
    fn pirates_write_in_red() {
        let entry = |source: &str| Entry {
            time: 0,
            source: source.into(),
            text: "Мы тебя видим. Свет можешь не гасить".into(),
            tone: Tone::Deadly,
            city: false,
        };
        let colors = |source| {
            let lines = entry_lines(&entry(source), 30);
            assert!(lines.len() > 1);
            lines[0].spans[1..].iter().map(|span| span.style.fg.unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(colors(PIRATES), [Color::LightRed, Color::LightRed]);
        assert_eq!(colors("Радар"), [palette::voice("Радар"), Color::LightRed]);
    }

    #[test]
    fn every_hint_line_fits_the_smallest_screen() {
        let width = |app: &App| -> usize {
            1 + hints(app)
                .iter()
                .map(|(key, text, _)| {
                    let text = if text.is_empty() { 0 } else { text.chars().count() + 1 };
                    key.chars().count() + text + 1
                })
                .sum::<usize>()
        };
        let mut app = app();
        for expanded in [false, true] {
            app.expanded = expanded;
            for _ in 0..4 {
                assert!(width(&app) <= 81, "{:?}: {}", app.window, width(&app));
                app.press(KeyCode::Tab);
            }
        }
        for key in ['r', 't'] {
            app.press(KeyCode::Char(key));
            assert!(width(&app) <= 81, "{key}: {}", width(&app));
        }
    }

    #[test]
    fn end_screen_mentions_pension() {
        let mut app = app();
        app.over = true;
        assert!(rendered(&app, 80, 24).contains("Соседи прилетят через неделю"));
    }

    #[test]
    fn wrapping_keeps_every_word() {
        let text = "Кислорода на складе много, но почти весь он – часть горючего.";
        let rows = wrap(text, 20, 8);
        assert_eq!(rows.join(" "), text);
        assert!(rows.iter().all(|row| row.chars().count() <= 20) && rows[0].chars().count() <= 12);
    }
}
