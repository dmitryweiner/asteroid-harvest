//! Холст вместо терминала: рисует клетки `ratatui` в браузере.

use std::convert::Infallible;

use ratatui::backend::{Backend, ClearType, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};
use ratatui::style::{Color, Modifier};
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::grid::{Grid, fit};

const FONT: &str = "Menlo, Consolas, 'DejaVu Sans Mono', 'Liberation Mono', 'Roboto Mono', monospace";
const BACKGROUND: [u8; 3] = [13, 15, 20];
const TEXT: [u8; 3] = [205, 209, 216];
/// Шестнадцать основных цветов терминала.
const BASE: [[u8; 3]; 16] = [
    [0, 0, 0],
    [205, 72, 72],
    [86, 185, 92],
    [222, 180, 74],
    [84, 130, 222],
    [190, 104, 196],
    [72, 184, 196],
    [188, 193, 201],
    [98, 105, 118],
    [255, 110, 103],
    [132, 226, 132],
    [255, 224, 120],
    [126, 170, 255],
    [233, 142, 238],
    [122, 230, 238],
    [255, 255, 255],
];

pub struct Canvas {
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    /// Ширина буквы к высоте шрифта.
    letter: f64,
    pub density: f64,
    pub grid: Grid,
}

impl Canvas {
    /// `None` – браузер не умеет рисовать.
    pub fn new(canvas: HtmlCanvasElement) -> Option<Canvas> {
        let context = canvas.get_context("2d").ok()??.dyn_into::<CanvasRenderingContext2d>().ok()?;
        context.set_font(&format!("100px {FONT}"));
        let letter = context.measure_text("M").map_or(0.6, |size| size.width() / 100.0);
        let mut canvas =
            Canvas { canvas, context, letter, density: 1.0, grid: fit(800.0, 600.0, 1.0, letter) };
        canvas.resize();
        Some(canvas)
    }

    /// Подгоняет сетку под окно. Возвращает, изменилось ли что-нибудь.
    pub fn resize(&mut self) -> bool {
        let Some(window) = web_sys::window() else { return false };
        let density = window.device_pixel_ratio().max(0.5);
        let size = |points: i32| (f64::from(points.max(1)) * density).floor();
        // Место холсту отводит страница.
        let (width, height) = (size(self.canvas.client_width()), size(self.canvas.client_height()));
        let same = f64::from(self.canvas.width()) == width && f64::from(self.canvas.height()) == height;
        if same && self.density == density {
            return false;
        }
        self.density = density;
        self.canvas.set_width(width as u32);
        self.canvas.set_height(height as u32);
        self.grid = fit(width, height, density, self.letter);
        self.context.set_text_baseline("middle");
        self.wipe();
        true
    }

    fn wipe(&self) {
        self.context.set_fill_style_str(&css(BACKGROUND));
        self.context.fill_rect(0.0, 0.0, f64::from(self.canvas.width()), f64::from(self.canvas.height()));
    }

    fn paint(&self, column: u16, row: u16, cell: &Cell) {
        let (width, height) = (f64::from(self.grid.cell.0), f64::from(self.grid.cell.1));
        let (x, y) = (f64::from(column) * width, f64::from(row) * height);
        let (mut fore, mut back) = (rgb(cell.fg, TEXT), rgb(cell.bg, BACKGROUND));
        if cell.modifier.contains(Modifier::REVERSED) {
            std::mem::swap(&mut fore, &mut back);
        }
        self.context.set_fill_style_str(&css(back));
        self.context.fill_rect(x, y, width, height);
        let symbol = cell.symbol();
        if symbol == " " {
            return;
        }
        self.context.set_fill_style_str(&css(fore));
        if self.block(symbol, x, y, width, height, mixed(fore, back))
            || self.lines(symbol, x, y, width, height)
        {
            return;
        }
        let bold = if cell.modifier.contains(Modifier::BOLD) { "bold " } else { "" };
        self.context.set_font(&format!("{bold}{}px {FONT}", self.grid.font));
        // Сглаженный край буквы не должен попасть в соседнюю клетку: её потом никто не сотрёт.
        self.context.save();
        self.context.begin_path();
        self.context.rect(x, y, width, height);
        self.context.clip();
        // Знак из чужого шрифта бывает шире клетки: его сжимаем.
        let _ = self.context.fill_text_with_max_width(symbol, x, y + height * 0.53, width);
        self.context.restore();
    }

    /// Закрашенные клетки: из шрифта они не заполняют всё место.
    fn block(
        &self,
        symbol: &str,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        shade: impl Fn(f64) -> [u8; 3],
    ) -> bool {
        let (y, height, part) = match symbol {
            "█" => (y, height, 1.0),
            "▓" => (y, height, 0.75),
            "▒" => (y, height, 0.5),
            "░" => (y, height, 0.25),
            "▀" => (y, (height / 2.0).round(), 1.0),
            "▄" => (y + (height / 2.0).round(), height - (height / 2.0).round(), 1.0),
            _ => return false,
        };
        self.context.set_fill_style_str(&css(shade(part)));
        self.context.fill_rect(x, y, width, height);
        true
    }

    /// Рамки: в шрифте строка ниже клетки, и между чёрточками были бы щели.
    fn lines(&self, symbol: &str, x: f64, y: f64, width: f64, height: f64) -> bool {
        let Some([up, right, down, left]) = arms(symbol) else { return false };
        let thick = (self.density).round().max(1.0);
        let (middle_x, middle_y) = (x + (width / 2.0).floor(), y + (height / 2.0).floor());
        let gap = (width / 5.0).round().max(thick);
        let double = [up, right, down, left].map(|arm| arm == 2);
        let bar = |from: (f64, f64), to: (f64, f64)| {
            self.context.fill_rect(from.0, from.1, to.0 - from.0, to.1 - from.1);
        };
        // Где начинается одна из двух чёрточек: снаружи угла раньше, внутри позже.
        let start = |near: bool, far: bool| {
            if near {
                gap
            } else if far {
                -gap
            } else {
                0.0
            }
        };
        let offsets = |arm: u8| if arm == 2 { vec![-gap, gap] } else { vec![0.0] };
        if right > 0 {
            for shift in offsets(right) {
                let from =
                    if shift < 0.0 { start(double[0], double[2]) } else { start(double[2], double[0]) };
                bar((middle_x + from, middle_y + shift), (x + width, middle_y + shift + thick));
            }
        }
        if left > 0 {
            for shift in offsets(left) {
                let to = if shift < 0.0 { start(double[0], double[2]) } else { start(double[2], double[0]) };
                bar((x, middle_y + shift), (middle_x - to + thick, middle_y + shift + thick));
            }
        }
        if down > 0 {
            for shift in offsets(down) {
                let from =
                    if shift < 0.0 { start(double[3], double[1]) } else { start(double[1], double[3]) };
                bar((middle_x + shift, middle_y + from), (middle_x + shift + thick, y + height));
            }
        }
        if up > 0 {
            for shift in offsets(up) {
                let to = if shift < 0.0 { start(double[3], double[1]) } else { start(double[1], double[3]) };
                bar((middle_x + shift, y), (middle_x + shift + thick, middle_y - to + thick));
            }
        }
        true
    }
}

/// Куда от середины идут чёрточки: вверх, вправо, вниз, влево. 1 – одна, 2 – двойная.
fn arms(symbol: &str) -> Option<[u8; 4]> {
    Some(match symbol {
        "─" => [0, 1, 0, 1],
        "│" => [1, 0, 1, 0],
        "┌" => [0, 1, 1, 0],
        "┐" => [0, 0, 1, 1],
        "└" => [1, 1, 0, 0],
        "┘" => [1, 0, 0, 1],
        "├" => [1, 1, 1, 0],
        "┤" => [1, 0, 1, 1],
        "┬" => [0, 1, 1, 1],
        "┴" => [1, 1, 0, 1],
        "┼" => [1, 1, 1, 1],
        "═" => [0, 2, 0, 2],
        "║" => [2, 0, 2, 0],
        "╔" => [0, 2, 2, 0],
        "╗" => [0, 0, 2, 2],
        "╚" => [2, 2, 0, 0],
        "╝" => [2, 0, 0, 2],
        "╞" => [1, 2, 1, 0],
        "╡" => [1, 0, 1, 2],
        "╫" => [2, 1, 2, 1],
        "╤" => [0, 2, 1, 2],
        "╧" => [1, 2, 0, 2],
        "╣" => [2, 0, 2, 2],
        "╠" => [2, 2, 2, 0],
        _ => return None,
    })
}

fn css([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// Смесь цвета знака и фона: столько цвета, сколько в доле.
fn mixed(fore: [u8; 3], back: [u8; 3]) -> impl Fn(f64) -> [u8; 3] {
    move |part| {
        std::array::from_fn(|index| {
            (f64::from(fore[index]) * part + f64::from(back[index]) * (1.0 - part)).round() as u8
        })
    }
}

fn rgb(color: Color, default: [u8; 3]) -> [u8; 3] {
    let index = match color {
        Color::Reset => return default,
        Color::Rgb(red, green, blue) => return [red, green, blue],
        Color::Black => 0,
        Color::Red => 1,
        Color::Green => 2,
        Color::Yellow => 3,
        Color::Blue => 4,
        Color::Magenta => 5,
        Color::Cyan => 6,
        Color::Gray => 7,
        Color::DarkGray => 8,
        Color::LightRed => 9,
        Color::LightGreen => 10,
        Color::LightYellow => 11,
        Color::LightBlue => 12,
        Color::LightMagenta => 13,
        Color::LightCyan => 14,
        Color::White => 15,
        Color::Indexed(index) => index,
    };
    match index {
        0..=15 => BASE[index as usize],
        // Куб 6×6×6, а за ним 24 оттенка серого – так в любом терминале.
        16..=231 => {
            let level = |value: u8| if value == 0 { 0 } else { 55 + 40 * value };
            let index = index - 16;
            [level(index / 36), level(index / 6 % 6), level(index % 6)]
        }
        232.. => [8 + 10 * (index - 232); 3],
    }
}

impl Backend for Canvas {
    type Error = Infallible;

    fn draw<'a, I: Iterator<Item = (u16, u16, &'a Cell)>>(&mut self, content: I) -> Result<(), Infallible> {
        for (x, y, cell) in content {
            self.paint(x, y, cell);
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    fn show_cursor(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    fn get_cursor_position(&mut self) -> Result<Position, Infallible> {
        Ok(Position::ORIGIN)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, _: P) -> Result<(), Infallible> {
        Ok(())
    }

    fn clear(&mut self) -> Result<(), Infallible> {
        self.wipe();
        Ok(())
    }

    fn clear_region(&mut self, _: ClearType) -> Result<(), Infallible> {
        self.clear()
    }

    fn size(&self) -> Result<Size, Infallible> {
        Ok(Size::new(self.grid.columns, self.grid.rows))
    }

    fn window_size(&mut self) -> Result<WindowSize, Infallible> {
        let pixels = Size::new(self.canvas.width() as u16, self.canvas.height() as u16);
        Ok(WindowSize { columns_rows: self.size()?, pixels })
    }

    fn flush(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}
