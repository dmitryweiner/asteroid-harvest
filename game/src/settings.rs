//! Настройки пульта. Лежат отдельно от сохранения, чтобы пережить старателя.

#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::{fs, io};

use serde::{Deserialize, Serialize};

/// Какие звуки слышно.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Volume {
    #[default]
    All,
    /// Только тревоги.
    Alarms,
    Silence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Показывать в журнале разговоры в эфире. Сначала выключено: шутки быстро приедаются.
    pub ether: bool,
    /// Показывать объявления Цереры. Продажи и оплата видны всегда.
    pub ceres: bool,
    /// Показывать добрые новости: кто родился, что построили. Об акциях говорят всегда.
    pub good_news: bool,
    pub volume: Volume,
    /// Замедлять время, когда нападают пираты.
    pub slow_down: bool,
    /// Открывать окна о важных событиях.
    pub windows: bool,
    /// Слушать мышь. Пока она работает, терминал не выделяет текст.
    pub mouse: bool,
    /// Играть звук не на чем. Это не выбор игрока, поэтому в файл не пишется.
    #[serde(skip)]
    pub mute: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            ether: false,
            ceres: false,
            good_news: true,
            volume: Volume::All,
            slow_down: true,
            windows: true,
            mouse: true,
            mute: false,
        }
    }
}

/// Что меняет пункт на странице настроек.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Ether,
    Ceres,
    GoodNews,
    SlowDown,
    Windows,
    Mouse,
    Volume(Volume),
}

impl Settings {
    pub fn switch(&mut self, what: Switch) {
        match what {
            Switch::Ether => self.ether = !self.ether,
            Switch::Ceres => self.ceres = !self.ceres,
            Switch::GoodNews => self.good_news = !self.good_news,
            Switch::SlowDown => self.slow_down = !self.slow_down,
            Switch::Windows => self.windows = !self.windows,
            Switch::Mouse => self.mouse = !self.mouse,
            Switch::Volume(volume) => self.volume = volume,
        }
    }

    /// Испорченные настройки – это обычные настройки: из-за них не стоит отказываться играть.
    pub fn decode(text: &str) -> Settings {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn encode(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Settings {
    /// Файл лежит рядом с сохранением.
    pub fn path(save: &Path) -> PathBuf {
        save.with_file_name("settings.json")
    }

    /// Без файла игра идёт с обычными настройками.
    pub fn load(path: &Path) -> Settings {
        fs::read_to_string(path).map_or_else(|_| Settings::default(), |text| Settings::decode(&text))
    }

    pub fn store(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, self.encode())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_restart_and_a_broken_file() {
        let folder = std::env::temp_dir().join(format!("asteroid-harvest-settings-{}", std::process::id()));
        let path = Settings::path(&folder.join("save.json"));
        assert_eq!(Settings::load(&path), Settings::default());
        let mut settings = Settings::default();
        settings.switch(Switch::Ether);
        settings.switch(Switch::Volume(Volume::Alarms));
        settings.store(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);
        // Файл от старой версии, где чего-то ещё не было.
        fs::write(&path, "{\"ceres\":true}").unwrap();
        assert_eq!(Settings::load(&path), Settings { ceres: true, ..Settings::default() });
        fs::write(&path, "не json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        fs::remove_dir_all(&folder).unwrap();
    }
}
