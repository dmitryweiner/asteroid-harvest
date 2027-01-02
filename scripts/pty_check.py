#!/usr/bin/env python3
"""Запускает игру в псевдотерминале, нажимает клавиши и проверяет, что терминал остался цел.

Запуск:  python3 scripts/pty_check.py [клавиши] [--size 80x24] [--dump файл] [--bin путь] [--save файл]
Пример:  python3 scripts/pty_check.py q
В клавишах \\e – Esc, \\r – Enter, \\p – пауза в полсекунды. Сохранение лежит во временном каталоге,
настоящее не трогается, звук выключен. --dump пишет сырой вывод игры: его можно показать эмулятору терминала (pyte).
Код возврата 0, если игра вышла сама и терминал восстановлен.
"""
import argparse, fcntl, os, pty, select, shutil, struct, subprocess, sys, tempfile, termios, time

args = argparse.ArgumentParser()
args.add_argument("keys", nargs="?", default="q")
args.add_argument("--size", default="80x24")
args.add_argument("--dump")
args.add_argument("--bin", default="target/debug/asteroid-harvest")
args.add_argument("--save", help="начать с копии этого сохранения, сам файл не меняется")
args = args.parse_args()

width, height = map(int, args.size.split("x"))
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
before = termios.tcgetattr(slave)
out = b""


def drain(seconds):
    global out
    end = time.time() + seconds
    while time.time() < end:
        if select.select([master], [], [], 0.05)[0]:
            out += os.read(master, 65536)


with tempfile.TemporaryDirectory() as home:
    if args.save:
        shutil.copy(args.save, os.path.join(home, "save.json"))
    with open(os.path.join(home, "settings.json"), "w") as settings:
        settings.write('{"volume": "Silence"}')
    env = dict(os.environ, TERM="xterm-256color", ASTEROID_HARVEST_SAVE=os.path.join(home, "save.json"))
    game = subprocess.Popen([args.bin], stdin=slave, stdout=slave, stderr=slave, env=env, start_new_session=True)
    drain(1)
    keys = args.keys.replace("\\r", "\r").replace("\\e", "\x1b")
    for part in keys.split("\\p"):
        for key in part:
            os.write(master, key.encode())
            drain(0.12)
        drain(0.5)
    try:
        code = game.wait(timeout=3)
    except subprocess.TimeoutExpired:
        game.kill()
        code = None
    drain(0.3)

if args.dump:
    open(args.dump, "wb").write(out)
restored = termios.tcgetattr(slave) == before
left = out.rfind(b"\x1b[?1049l") > out.rfind(b"\x1b[?1049h") >= 0
# Мышь включают при запуске, и если её не выключить, терминал после игры будет печатать мусор на каждый щелчок.
mouse = out.rfind(b"\x1b[?1000l") > out.rfind(b"\x1b[?1000h") >= 0
print(
    f"код выхода: {code}, режим терминала восстановлен: {restored}, запасной экран закрыт: {left}, "
    f"мышь отпущена: {mouse}"
)
sys.exit(0 if code is not None and restored and left and mouse else 1)
