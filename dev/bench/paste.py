"""Pastes into a terminal with its menu, by mouse, and with the keyboard. Says whether the text came.
In 2026-12 Paste in the menus of GTK apps pasted nothing (the plugin lux-menu-paste).

usage: dev/bench.sh --run python3 dev/bench/paste.py    (about 10 seconds)
"""

import json
import os
import socket
import struct
import subprocess
import sys
import tempfile
import time

# From where the menu is opened to its "Paste".
PASTE = (57, 98)
TEXT = "pasted text"

connection = socket.socket(socket.AF_UNIX)
connection.settimeout(5)
connection.connect(os.environ["WAYFIRE_SOCKET"])


def read(size):
    data = b""
    while len(data) < size:
        part = connection.recv(size - len(data))
        if not part:
            sys.exit("paste: Wayfire is gone")
        data += part
    return data


def call(method, **data):
    message = json.dumps({"method": method, "data": data}).encode()
    connection.sendall(struct.pack("<I", len(message)) + message)
    reply = json.loads(read(struct.unpack("<I", read(4))[0]))
    if isinstance(reply, dict) and "error" in reply:
        sys.exit(f"paste: {method}: {reply['error']}")
    return reply


def click(x, y, button):
    # Two steps: a menu goes by the pointer's motion.
    for step in (8, 0):
        call("stipc/move_cursor", x=x - step, y=y)
        time.sleep(0.15)
    for mode in ("press", "release"):
        call("stipc/feed_button", combo=button, mode=mode)
        time.sleep(0.05)
    time.sleep(0.6)


def keys(*names):
    for name in names:
        call("stipc/feed_key", key=name, state=True)
    for name in reversed(names):
        call("stipc/feed_key", key=name, state=False)
    time.sleep(0.5)


def by_menu(x, y):
    click(x, y, "BTN_RIGHT")
    click(x + PASTE[0], y + PASTE[1], "BTN_LEFT")


def by_keyboard(x, y):
    keys("KEY_LEFTCTRL", "KEY_LEFTSHIFT", "KEY_V")


def window():
    return next((v for v in call("window-rules/list-views")
                 if v["mapped"] and v["app-id"] == "org.gnome.Ptyxis" and v["role"] == "toplevel"), None)


failed = False
with tempfile.TemporaryDirectory() as folder:
    # Ptyxis starts its shell with it, and there's no systemd here.
    stub = os.path.join(folder, "systemd-run")
    with open(stub, "w") as file:
        file.write('#!/bin/sh\nwhile :; do case $1 in --) shift; break ;; -*) shift ;; *) break ;; esac; done\nexec "$@"\n')
    os.chmod(stub, 0o755)
    subprocess.run(["wl-copy", TEXT], check=True)
    for name, paste in (("keyboard", by_keyboard), ("menu", by_menu), ("menu again", by_menu)):
        typed = os.path.join(folder, "typed")
        open(typed, "w").close()
        terminal = subprocess.Popen(
            ["ptyxis", "-s", "--new-window", "--", "sh", "-c", f"cat > {typed}"],
            env=dict(os.environ, PATH=f"{folder}:{os.environ['PATH']}"), stderr=subprocess.DEVNULL)
        end = time.monotonic() + 10
        while not window():
            if time.monotonic() > end:
                sys.exit("paste: no window")
            time.sleep(0.05)
        time.sleep(1)
        view = window()
        call("window-rules/focus-view", id=view["id"])
        time.sleep(0.2)
        paste(view["geometry"]["x"] + 200, view["geometry"]["y"] + 200)
        keys("KEY_ENTER")
        with open(typed) as file:
            came = file.read() == TEXT + "\n"
        failed |= not came
        print(f"{name}: {'pasted' if came else 'NOTHING PASTED'}")
        terminal.terminate()
        terminal.wait(5)
        while window():
            time.sleep(0.05)
sys.exit(failed)
