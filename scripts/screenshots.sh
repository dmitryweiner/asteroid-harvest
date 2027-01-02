#!/usr/bin/env bash
# Переснимает картинки для README и docs/GUIDE.md в docs/screenshots. Запускать, когда изменился вид пульта.
# Снимает настоящую игру в настоящем терминале, партии готовит тест print_screen. Настоящее сохранение не трогает.
# Нужны vhs (brew install vhs), python3 с Pillow и шрифт Menlo, то есть Mac.
#
#   scripts/screenshots.sh              все снимки, около трёх минут
#   scripts/screenshots.sh main radar   только эти
set -euo pipefail
cd "$(dirname "$0")/.."

out=docs/screenshots
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"
cargo build -q
game=$PWD/target/debug/asteroid-harvest
only=" $* "
windows=false

# Столько настоящих секунд. На ×3600 секунда – это час.
hours() { printf '~%.0s' $(seq "$1"); }

# Партия как в инструкции: вода, переработчик, углеводороды, первый рейс, дорога домой. Обозначения клавиш – у print_screen.
start='sv>>>v>vvvv>>>m><5!!!!!!!!!!!!<'
trip="$start$(hours 20)sv>>>>vv>>>$(hours 90)sv>>>>vvvv>vv>>$(hours 640)sv>vvvv>>>$(hours 150)"

# shot имя партия клавиши…: клавиши в самой игре записаны командами vhs, по одной в аргументе.
shot() {
  local name=$1 state=$2
  shift 2
  [[ $only == "  " || $only == *" $name "* ]] || return 0
  # Окна о важном перехватили бы клавиши, поэтому они есть только на своём снимке.
  KEYS=$state WINDOWS=no SAVE=$work/save.json cargo test -q -p asteroid-harvest print_screen -- --ignored >/dev/null
  # Настройки могли остаться от прежнего снимка.
  echo '{"volume": "Silence", "windows": '"$windows"', "mouse": false}' >"$work/settings.json"
  {
    cat <<TAPE
Output "$work/film.gif"
Set Shell "bash"
Set FontFamily "Menlo"
Set FontSize 20
Set LetterSpacing 0
Set Width 1200
Set Height 720
Set Padding 12
Set Theme {"name": "pult", "background": "#0d1117", "foreground": "#c9d1d9", "black": "#0d1117", "red": "#f47067", "green": "#57ab5a", "yellow": "#e0b341", "blue": "#539bf5", "magenta": "#c678dd", "cyan": "#39c5cf", "white": "#c9d1d9", "brightBlack": "#768390", "brightRed": "#ff7b72", "brightGreen": "#7ee787", "brightYellow": "#f2cc60", "brightBlue": "#79c0ff", "brightMagenta": "#e29bff", "brightCyan": "#76e3ea", "brightWhite": "#ffffff", "cursor": "#0d1117", "selection": "#264f78"}
Hide
Type "ASTEROID_HARVEST_SAVE=$work/save.json $game"
Enter
Sleep 1500ms
Type "1"
Sleep 4500ms
TAPE
    for key in "$@"; do printf '%s\nSleep 150ms\n' "$key"; done
    cat <<TAPE
Sleep 500ms
Show
Sleep 300ms
Screenshot "$work/$name.png"
Sleep 300ms
Hide
Type "qq"
Sleep 300ms
TAPE
  } >"$work/$name.tape"
  vhs "$work/$name.tape" >"$work/log" 2>&1 || { cat "$work/log" >&2; return 1; }
  python3 - "$work/$name.png" "$out" <<'PYTHON'
import os, sys
from PIL import Image, ImageDraw, ImageFont

source, out = sys.argv[1:]
picture = Image.open(source).convert("RGB")
name = os.path.basename(source)
# Без палитры: она съедает редкие цвета, например Цереру на карте.
picture.save(os.path.join(out, name), optimize=True)
if name == "main.png":
    # Тот же пульт с номерами для инструкции: они объяснены под снимком в docs/GUIDE.md.
    places = [(316, 36), (616, 36), (862, 60), (1040, 60), (700, 468), (1130, 450), (700, 630), (1130, 630), (975, 684)]
    draw = ImageDraw.Draw(picture)
    font = ImageFont.truetype("/System/Library/Fonts/Menlo.ttc", 19, index=1)
    for number, (x, y) in enumerate(places, 1):
        draw.ellipse((x - 14, y - 14, x + 14, y + 14), fill="#f78166")
        draw.text((x, y), str(number), font=font, fill="#0d1117", anchor="mm")
    picture.save(os.path.join(out, "main-numbered.png"), optimize=True)
PYTHON
  echo "$out/$name.png"
}

shot main "$trip"
shot order '' 'Type "s"' Down Enter Enter Enter Enter 'Down 4' Enter 'Down 2' Enter
shot module "$start$(hours 20)sv>>>>vv>>>$(hours 90)mvvv>>$(hours 40)" 'Type "m"'
shot map "$trip" Tab Enter
shot telescope "$trip" 'Type "t"' 'Down 5'
shot rock "$trip" 'Type "t"' 'Down 5' Enter 'Down 2' Enter
# Час на ×3600 – секунда, снимок откроется сам.
shot earth "$trip" 'Type "t"' 'Down 2' Enter 'Down 3' Enter 'Type "5"' 'Sleep 1500ms' 'Type "1"'
shot saturn "$trip" 'Type "t"' 'Down 2' Enter 'Down 6' Enter 'Type "5"' 'Sleep 1500ms' 'Type "1"'
shot neighbours "$trip" 'Type "n"' Enter
windows=true shot notice '' 'Type "c"' 'Up 2' Enter
shot radar "$trip#4~~~~~~4~~~" 'Type "r"' 'Type "-"'
shot defence "$trip#4~~~~~~4~~~~3~~~~~~~~" 'Type "b"' Enter
