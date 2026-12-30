# Asteroid Harvest

Неторопливая консольная игра про старателя в поясе астероидов: сотни тысяч километров, перелёты по неделе
и астероиды, большинство которых – просто камни.

```sh
cargo run --release
```

Нужен Rust 1.88 или новее и терминал не меньше 80×24.

Подсказки – на экране, помощь – по клавише `?`. Игра сохраняется сама в `~/.local/share/asteroid-harvest/save.json`
(или туда, куда указывает `ASTEROID_HARVEST_SAVE`). Когда старатель погибает, сохранение стирается.

- Мир игры – [docs/LEGEND.md](docs/LEGEND.md)
- Правила – [docs/SPEC.md](docs/SPEC.md)
- План первой версии – [plans/2026-12-30-first-version.md](plans/2026-12-30-first-version.md)

## Лицензия

GPL-3.0-or-later, полный текст в [LICENSE](LICENSE).
