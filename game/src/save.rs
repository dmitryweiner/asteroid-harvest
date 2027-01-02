//! Единственное сохранение. Пишется само, а при гибели старателя стирается.

use serde::{Deserialize, Serialize};

use crate::game::Game;

/// Увеличивать, когда меняется устройство мира: старое сохранение тогда не прочитать.
const VERSION: u32 = 1;

#[derive(Serialize)]
struct Written<'a> {
    version: u32,
    game: &'a Game,
}

#[derive(Deserialize)]
struct Read {
    game: Game,
}

#[derive(Deserialize)]
struct Header {
    version: u32,
}

/// Партия текстом: так она лежит и в файле, и в браузере.
pub fn encode(game: &Game) -> serde_json::Result<String> {
    serde_json::to_string(&Written { version: VERSION, game })
}

/// Читает партию. Ошибка – словами для игрока.
pub fn decode(text: &str) -> Result<Game, String> {
    let broken = |error| format!("сохранение повреждено ({error})");
    let header: Header = serde_json::from_str(text).map_err(broken)?;
    if header.version != VERSION {
        return Err(format!("сохранение от другой версии игры ({})", header.version));
    }
    let read: Read = serde_json::from_str(text).map_err(broken)?;
    let mut game = read.game;
    // В партии, начатой до соседей, они селятся при первом запуске.
    game.world.enliven();
    Ok(game)
}

#[cfg(not(target_arch = "wasm32"))]
pub use file::{default_path, erase, load, store};

#[cfg(not(target_arch = "wasm32"))]
mod file {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::{env, fs, io};

    use super::{decode, encode};
    use crate::game::Game;

    /// Где лежит сохранение. `ASTEROID_HARVEST_SAVE` позволяет держать его в другом месте, например в тестах.
    pub fn default_path() -> io::Result<PathBuf> {
        if let Some(path) = env::var_os("ASTEROID_HARVEST_SAVE") {
            return Ok(path.into());
        }
        let data = env::var_os("XDG_DATA_HOME")
            .or_else(|| env::var_os("APPDATA"))
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".local/share")))
            .ok_or_else(|| io::Error::other("не понять, где хранить сохранение: нет переменной HOME"))?;
        Ok(data.join("asteroid-harvest").join("save.json"))
    }

    /// Читает сохранение. `None` – его ещё нет.
    pub fn load(path: &Path) -> io::Result<Option<Game>> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        // Файл не трогаем: вдруг это чья-то долгая жизнь.
        let broken = |why| {
            io::Error::other(format!("{why}: {}. Уберите этот файл, чтобы начать заново", path.display()))
        };
        decode(&text).map(Some).map_err(broken)
    }

    /// Пишет рядом и подменяет старый файл, чтобы сбой на полпути его не испортил.
    pub fn store(path: &Path, game: &Game) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let fresh = path.with_extension("json.new");
        let mut file = fs::File::create(&fresh)?;
        file.write_all(encode(game)?.as_bytes())?;
        file.sync_all()?;
        fs::rename(&fresh, path)
    }

    pub fn erase(path: &Path) -> io::Result<()> {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;
    use std::{env, fs};

    /// Свой каталог на каждый тест, удаляется в конце.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = env::temp_dir().join(format!("asteroid-harvest-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            Folder(path)
        }

        fn save(&self) -> PathBuf {
            self.0.join("deep").join("save.json")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn game_continues_from_the_same_second() {
        let folder = Folder::new("same");
        let mut game = Game::new(5);
        game.speed = 4;
        game.advance(Duration::from_secs(30));
        store(&folder.save(), &game).unwrap();
        let mut loaded = load(&folder.save()).unwrap().unwrap();
        assert_eq!(loaded, game);
        game.advance(Duration::from_secs(30));
        loaded.advance(Duration::from_secs(30));
        assert_eq!(loaded, game);
        assert!(!folder.save().with_extension("json.new").exists());
    }

    #[test]
    fn no_file_is_a_new_life() {
        let folder = Folder::new("none");
        assert!(load(&folder.save()).unwrap().is_none());
        erase(&folder.save()).unwrap();
    }

    #[test]
    fn strange_files_are_refused_and_left_alone() {
        let folder = Folder::new("strange");
        store(&folder.save(), &Game::new(1)).unwrap();
        for text in ["не json", "{\"version\":999}", "{\"version\":1,\"game\":{}}"] {
            fs::write(folder.save(), text).unwrap();
            assert!(load(&folder.save()).is_err());
            assert_eq!(fs::read_to_string(folder.save()).unwrap(), text);
        }
    }

    #[test]
    fn death_erases_the_file() {
        let folder = Folder::new("death");
        store(&folder.save(), &Game::new(1)).unwrap();
        erase(&folder.save()).unwrap();
        assert!(load(&folder.save()).unwrap().is_none());
    }

    /// Настоящая партия из версии 0.6.0: модуль в полёте, соседей и города ещё не было.
    #[test]
    fn save_from_an_older_version_opens_and_comes_to_life() {
        let mut game = decode(include_str!("../testdata/save-0.6.0.json")).unwrap();
        let view = game.view();
        assert!((2..=3).contains(&view.neighbours.len()));
        assert_eq!(view.ships.len(), 2);
        game.speed = 4;
        assert!(game.advance(Duration::from_secs(24 * 20)));
        assert_eq!(decode(&encode(&game).unwrap()).unwrap().world, game.world);
    }
}
