//! Рисование экрана.

use ratatui::Frame;
use ratatui::widgets::{Block, Paragraph, Wrap};

/// Наименьший терминал, в котором помещаются все панели.
pub const MIN_WIDTH: u16 = 80;
pub const MIN_HEIGHT: u16 = 24;

pub fn draw(frame: &mut Frame) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let text = format!(
            "Окно {}×{}, а пульту нужно хотя бы {MIN_WIDTH}×{MIN_HEIGHT}. Растяните, пожалуйста.",
            area.width, area.height
        );
        frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), area);
        return;
    }
    frame.render_widget(Block::bordered().title(" Asteroid Harvest "), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn rendered(width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(draw).unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn small_terminal_asks_to_grow() {
        let text = rendered(79, 24);
        assert!(text.contains("80×24"), "{text}");
    }

    #[test]
    fn normal_terminal_shows_the_panel() {
        assert!(rendered(80, 24).contains("Asteroid Harvest"));
    }
}
