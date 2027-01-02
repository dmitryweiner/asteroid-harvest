//! Размер знака в браузере: чтобы пульт занял весь экран и поместился целиком.

use crate::screen::{MIN_HEIGHT, MIN_WIDTH};

/// Сетка знаков, размеры в точках экрана.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub columns: u16,
    pub rows: u16,
    pub cell: (u32, u32),
    /// Высота шрифта.
    pub font: f64,
}

/// Высота строки к высоте шрифта.
const LINE: f64 = 1.25;
/// Удобный шрифт: чем шире экран, тем крупнее (от и до), а строка – примерно такой длины.
const FONT: (f64, f64) = (14.0, 24.0);
const COMFORTABLE: f64 = 112.0;

/// `width` и `height` – экран в точках, `density` – сколько их в одной точке страницы,
/// `letter` – ширина буквы к высоте шрифта.
pub fn fit(width: f64, height: f64, density: f64, letter: f64) -> Grid {
    let comfortable = (width / COMFORTABLE / letter).clamp(FONT.0 * density, FONT.1 * density);
    // На маленьком экране знаки мельче, зато 80×24 помещаются всегда.
    let font = comfortable
        .min(width / f64::from(MIN_WIDTH) / letter)
        .min(height / f64::from(MIN_HEIGHT) / LINE)
        .max(1.0);
    // Клетка из целых точек, иначе между рамками появятся щели.
    let cell = ((font * letter + 1e-6).floor().max(1.0), (font * LINE + 1e-6).floor().max(1.0));
    Grid {
        columns: (width / cell.0) as u16,
        rows: (height / cell.1) as u16,
        cell: (cell.0 as u32, cell.1 as u32),
        font,
    }
}

/// Какая клетка под этой точкой страницы.
pub fn cell_at(grid: &Grid, density: f64, x: f64, y: f64) -> (u16, u16) {
    let index = |place: f64, size: u32, count: u16| {
        ((place * density / f64::from(size)).max(0.0) as u16).min(count.saturating_sub(1))
    };
    (index(x, grid.cell.0, grid.columns), index(y, grid.cell.1, grid.rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_fits_every_screen() {
        // Телефон стоя и лёжа, ноутбук, большой экран.
        for (width, height, density) in
            [(390.0, 760.0, 3.0), (844.0, 340.0, 3.0), (1280.0, 720.0, 2.0), (2560.0, 1300.0, 1.0)]
        {
            let grid = fit(width * density, height * density, density, 0.6);
            assert!(grid.columns >= MIN_WIDTH && grid.rows >= MIN_HEIGHT, "{width}: {grid:?}");
            assert!(f64::from(grid.cell.0) * f64::from(grid.columns) <= width * density);
        }
        let phone = fit(844.0 * 3.0, 340.0 * 3.0, 3.0, 0.6);
        assert!(phone.cell.0 / 3 >= 6, "лёжа на телефоне ещё можно прочесть: {phone:?}");
    }

    #[test]
    fn click_finds_its_cell() {
        let grid = fit(1600.0, 960.0, 2.0, 0.6);
        let middle = |index: u16, size: u32| (f64::from(index) + 0.5) * f64::from(size) / 2.0;
        assert_eq!(cell_at(&grid, 2.0, middle(7, grid.cell.0), middle(3, grid.cell.1)), (7, 3));
        assert_eq!(cell_at(&grid, 2.0, 1e6, -5.0), (grid.columns - 1, 0));
    }
}
