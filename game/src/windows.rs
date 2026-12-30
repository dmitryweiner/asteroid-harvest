//! Окна пульта: какое активно, раскрыто ли оно и куда смотрит карта.

use world::Point;
use world::balance::REGION_RADIUS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Window {
    #[default]
    Journal,
    Map,
    Ships,
    Telescope,
}

impl Window {
    /// Порядок обхода клавишей Tab: по часовой стрелке, как окна стоят на экране.
    const ORDER: [Window; 4] = [Window::Journal, Window::Map, Window::Ships, Window::Telescope];

    pub fn next(self) -> Window {
        self.shifted(1)
    }

    pub fn previous(self) -> Window {
        self.shifted(Window::ORDER.len() - 1)
    }

    fn shifted(self, by: usize) -> Window {
        let now = Window::ORDER.iter().position(|window| *window == self).unwrap_or(0);
        Window::ORDER[(now + by) % Window::ORDER.len()]
    }
}

/// Сколько метров от середины карты до края, от крупного масштаба к мелкому.
/// На последнем вся область видна, даже если в середине модуль, а не Церера.
const ZOOMS: [i64; 6] = [75_000_000, 150_000_000, 300_000_000, 600_000_000, 1_200_000_000, 4_200_000_000];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapEye {
    /// `None` – карта следует за модулем.
    center: Option<Point>,
    zoom: usize,
}

impl Default for MapEye {
    fn default() -> MapEye {
        MapEye { center: None, zoom: 4 }
    }
}

impl MapEye {
    pub fn radius(&self) -> i64 {
        ZOOMS[self.zoom]
    }

    pub fn center(&self, home: Point) -> Point {
        self.center.unwrap_or(home)
    }

    pub fn closer(&mut self) {
        self.zoom = self.zoom.saturating_sub(1);
    }

    pub fn farther(&mut self) {
        self.zoom = (self.zoom + 1).min(ZOOMS.len() - 1);
    }

    /// Сдвигает на четверть видимого радиуса: `right` и `up` – в шагах. За край области не уходит.
    pub fn shift(&mut self, home: Point, right: i64, up: i64) {
        let step = self.radius() / 4;
        let from = self.center(home);
        let keep = |place: i64| place.clamp(-REGION_RADIUS, REGION_RADIUS);
        self.center = Some(Point::new(keep(from.x + right * step), keep(from.y + up * step)));
    }

    /// Снова следовать за модулем.
    pub fn go_home(&mut self) {
        self.center = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_goes_around_and_back() {
        let mut window = Window::Journal;
        for _ in 0..4 {
            assert_eq!(window.next().previous(), window);
            window = window.next();
        }
        assert_eq!(window, Window::Journal);
    }

    #[test]
    fn map_moves_zooms_and_returns() {
        let home = Point::km(1_000_000, 0);
        let mut eye = MapEye::default();
        assert_eq!(eye.center(home), home);
        eye.shift(home, -1, 1);
        assert_eq!(eye.center(home), Point::km(700_000, 300_000));
        for _ in 0..100 {
            eye.shift(home, 1, 0);
            eye.farther();
        }
        assert_eq!(eye.center(home).x, REGION_RADIUS);
        for _ in 0..100 {
            eye.closer();
        }
        assert_eq!(eye.radius(), ZOOMS[0]);
        eye.go_home();
        assert_eq!(eye.center(home), home);
    }

    #[test]
    fn farthest_zoom_shows_the_whole_region_from_home() {
        let farthest_home = world::balance::HOME_DISTANCE.1;
        assert!(ZOOMS[ZOOMS.len() - 1] >= REGION_RADIUS + farthest_home);
    }
}
