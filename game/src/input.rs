//! Клавиши и мышь: общее для терминала и браузера.

/// Клавиша. Названия те же, что у `crossterm`, но в браузере его нет.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCode {
    Char(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
}

/// Что сделала мышь или палец. Место – в клетках экрана.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouse {
    Move(u16, u16),
    Click(u16, u16),
    /// Правая кнопка – то же, что Esc.
    Back,
    Wheel {
        x: u16,
        y: u16,
        up: bool,
    },
}
