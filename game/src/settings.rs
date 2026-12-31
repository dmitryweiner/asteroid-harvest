//! Настройки пульта. Лежат отдельно от сохранения, чтобы пережить старателя.

use std::path::{Path, PathBuf};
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
    /// Показывать в журнале разговоры в эфире.
    pub ether: bool,
    /// Показывать объявления Цереры. Продажи и оплата видны всегда.
    pub ceres: bool,
    pub volume: Volume,
    /// Замедлять время, когда нападают пираты.
    pub slow_down: bool,
    /// Играть звук не на чем. Это не выбор игрока, поэтому в файл не пишется.
    #[serde(skip)]
    pub mute: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { ether: true, ceres: true, volume: Volume::All, slow_down: true, mute: false }
    }
}

/// Что меняет пункт на странице настроек.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Ether,
    Ceres,
    SlowDown,
    Volume(Volume),
}

impl Settings {
    pub fn switch(&mut self, what: Switch) {
        match what {
            Switch::Ether => self.ether = !self.ether,
            Switch::Ceres => self.ceres = !self.ceres,
            Switch::SlowDown => self.slow_down = !self.slow_down,
            Switch::Volume(volume) => self.volume = volume,
        }
    }

    /// Файл лежит рядом с сохранением.
    pub fn path(save: &Path) -> PathBuf {
        save.with_file_name("settings.json")
    }

    /// Без файла и с испорченным файлом игра идёт с обычными настройками: из-за них не стоит отказываться играть.
    pub fn load(path: &Path) -> Settings {
        fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    pub fn store(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, serde_json::to_string_pretty(self)?)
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
        fs::write(&path, "{\"ceres\":false}").unwrap();
        assert_eq!(Settings::load(&path), Settings { ceres: false, ..Settings::default() });
        fs::write(&path, "не json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        fs::remove_dir_all(&folder).unwrap();
    }
}
