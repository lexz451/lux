"""Copies in one program and pastes in X11 programs: in one that asks only once what there is, as
Wine does, and in a Windows program. Says whether the text came. In 2026-12 nothing could be pasted
into Wine programs (the plugin lux-x11-paste). It also copies there, and counts how often clipboard
histories hear of a copy.

usage: dev/bench.sh --xwayland --run python3 dev/bench/x11-paste.py [--without] [x11|wine]

About 40 seconds. It takes the host's Wine, with a folder of its own, and leaves the Windows program out
where that or mingw64-gcc (in the toolbox) is missing. --without turns the plugin off, to see it fail.
"""

import json
import os
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time

ROUNDS = 3
ARGUMENTS = sys.argv[1:]
WITHOUT = "--without" in ARGUMENTS
PARTS = [argument for argument in ARGUMENTS if argument != "--without"] or ["x11", "wine"]
HERE = os.path.dirname(os.path.abspath(__file__))
# The toolbox's wine-core alone never finishes setting up its folder.
WINE = "/run/host/usr/bin/wine"
MINGW = "x86_64-w64-mingw32-gcc"

connection = socket.socket(socket.AF_UNIX)
connection.settimeout(5)
connection.connect(os.environ["WAYFIRE_SOCKET"])


def read(size):
    data = b""
    while len(data) < size:
        part = connection.recv(size - len(data))
        if not part:
            sys.exit("x11-paste: Wayfire is gone")
        data += part
    return data


def call(method, **data):
    message = json.dumps({"method": method, "data": data}).encode()
    connection.sendall(struct.pack("<I", len(message)) + message)
    reply = json.loads(read(struct.unpack("<I", read(4))[0]))
    if isinstance(reply, dict) and "error" in reply:
        sys.exit(f"x11-paste: {method}: {reply['error']}")
    return reply


def keys(*names):
    for name in names:
        call("stipc/feed_key", key=name, state=True)
    for name in reversed(names):
        call("stipc/feed_key", key=name, state=False)
    time.sleep(0.15)


def window(name):
    end = time.monotonic() + 30
    while time.monotonic() < end:
        for view in call("window-rules/list-views"):
            if view["mapped"] and view["app-id"] == name and view["role"] == "toplevel":
                return view["id"]
        time.sleep(0.05)
    sys.exit(f"x11-paste: no window of {name}")


def focus(name):
    call("window-rules/focus-view", id=window(name))
    time.sleep(0.3)


copies = 0


def copy(text):
    """In a Wayland program, while a Wayland window has the keyboard."""
    global copies
    copies += 1
    focus("foot")
    subprocess.run(["wl-copy", text], check=True)
    time.sleep(0.4)


def content(path):
    with open(path) as file:
        return file.read()


def soon(ask, wanted):
    """What ask() says, as soon as that is what's wanted, or after two seconds."""
    end = time.monotonic() + 2
    while not wanted(answer := ask()) and time.monotonic() < end:
        time.sleep(0.05)
    return answer


failures = 0


def check(what, good, came=""):
    global failures
    failures += not good
    print(f"{what}: {'ok' if good else 'FAILED'}{'' if good or not came else f' ({came})'}", flush=True)


def select_all():
    # Wine's text field doesn't know Ctrl+A.
    keys("KEY_HOME")
    keys("KEY_LEFTSHIFT", "KEY_END")


def last_line(path):
    return (content(path).splitlines() or [""])[-1]


def x11(folder):
    program, output = os.path.join(folder, "x11-paste"), os.path.join(folder, "output")
    subprocess.run(["cc", os.path.join(HERE, "x11-paste.c"), "-o", program, "-lxcb", "-lxcb-xfixes"], check=True)
    with open(output, "w") as file:
        process = subprocess.Popen([program], stdout=file)
    window("x11-paste")
    for number in range(ROUNDS):
        text = f"to X11, {number}"
        copy(text)
        focus("x11-paste")
        line = soon(lambda: last_line(output), lambda line: line.startswith("offered") and line != "offered 0")
        check("X11, asks once", line.startswith("offered") and line != "offered 0", line)
        keys("KEY_V")
        line = soon(lambda: last_line(output), lambda line: line == f"pasted {text}")
        check("X11, asks when it pastes", line == f"pasted {text}", line)
    process.terminate()
    process.wait()


def wine(folder):
    global copies
    program, typed = os.path.join(folder, "edit-field.exe"), os.path.join(folder, "typed")
    subprocess.run([MINGW, os.path.join(HERE, "edit-field.c"), "-o", program, "-lgdi32"], check=True)
    # Without Mono and Gecko, which it would ask to download, and without entries in menus.
    environment = dict(os.environ, WINEPREFIX=os.path.join(folder, "prefix"), WINEDEBUG="-all",
                       WINEDLLOVERRIDES="mscoree=;mshtml=;winemenubuilder.exe=")

    def has(text):
        return soon(lambda: content(typed), lambda came: came == text)

    open(typed, "w").close()
    copy("copied before")
    process = subprocess.Popen([WINE, program, "Z:" + typed.replace("/", "\\")], env=environment,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        focus("edit-field.exe")
        keys("KEY_LEFTCTRL", "KEY_V")
        came = has("copied before")
        check("Wine, copied before it started", came == "copied before", came)
        for number in range(ROUNDS):
            # lux-mac-keys has Cmd next to the space bar.
            for name, key in (("Ctrl", "KEY_LEFTCTRL"), ("Cmd", "KEY_LEFTALT")):
                text = f"to Wine, {name} {number}"
                copy(text)
                focus("edit-field.exe")
                select_all()
                keys(key, "KEY_V")
                came = has(text)
                check(f"Wine, {name}+V", came == text, came)
            # And back: what's typed there, to a Wayland program.
            select_all()
            keys("KEY_W")
            keys(f"KEY_{number + 1}")
            select_all()
            keys("KEY_LEFTCTRL", "KEY_C")
            copies += 1
            focus("foot")
            came = subprocess.run(["wl-paste", "-n"], capture_output=True, text=True, timeout=5).stdout
            check("copied in Wine", came == f"w{number + 1}", came)
            focus("edit-field.exe")
            keys("KEY_END")
            keys("KEY_LEFTCTRL", "KEY_V")
            came = has(f"w{number + 1}" * 2)
            check("copied and pasted in Wine", came == f"w{number + 1}" * 2, came)
    finally:
        subprocess.run([f"{WINE}server", "-k"], env=environment)
        process.wait(10)


if WITHOUT:
    plugins = call("wayfire/get-config-option", option="core/plugins")["value"]
    call("wayfire/set-config-options", **{"core/plugins": plugins.replace("lux-x11-paste ", "")})
with tempfile.TemporaryDirectory() as folder:
    heard = os.path.join(folder, "heard")
    other = subprocess.Popen(["foot", "sleep", "infinity"], stderr=subprocess.DEVNULL)
    copy("first")
    with open(heard, "w") as file:
        history = subprocess.Popen(["wl-paste", "--watch", "sh", "-c", "echo $CLIPBOARD_STATE"], stdout=file)
    time.sleep(0.3)
    try:
        if "x11" in PARTS:
            x11(folder)
        if "wine" in PARTS:
            if os.access(WINE, os.X_OK) and shutil.which(MINGW):
                wine(folder)
            else:
                print("Wine: not tried, the host has none, or mingw64-gcc is missing")
        time.sleep(0.3)
        # Not when it's emptied, as at the end of Wine.
        states = content(heard).split()
        times = len(states) - states.count("nil")
        check("histories hear of each copy once", times == copies, f"{times} times for {copies}: {states}")
    finally:
        history.terminate()
        other.terminate()
sys.exit(failures > 0)
