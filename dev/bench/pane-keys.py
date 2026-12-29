"""The keys for the command center and the notifications, with the shortcuts of a Mac and
without: they open and close each on the screen in use, the app in front is told nothing of
them, and nothing opens on the lock screen. lux-bridge, lux-shell and lux-notifications run, on
an empty system bus. Also that Cmd+C still copies, and that a key changed in Settings counts.

usage: dev/bench.sh --run python3 dev/bench/pane-keys.py DIR [--mode mac|other]

DIR has the shell's programs, shell/target/release for one.
"""

import os
import subprocess
import sys
import time

sys.dont_write_bytecode = True
from switcher import (close_window, focused, ipc, key, lock_screen, open_window, programs, tap, told, unlock,
                      wait)

SHELL = os.path.realpath(sys.argv[1])
MODES = [sys.argv[3]] if sys.argv[2:3] == ["--mode"] else ["mac", "other"]
CONFIG = os.environ["XDG_CONFIG_HOME"]
WAYFIRE_INI = os.path.join(os.path.dirname(CONFIG), "wayfire.ini")
NAME = "io.github.lexz451.Lux.Notifications"
assert CONFIG.startswith("/tmp/") and "/tmp/" in os.environ["DBUS_SESSION_BUS_ADDRESS"], "not in dev/bench.sh"
CTRL, CMD, SUPER = "KEY_LEFTCTRL", "KEY_LEFTALT", "KEY_LEFTMETA"
# What is held, and the keys for the two.
KEYS = {"mac": ((CTRL, CMD), "KEY_C", "KEY_N"), "other": ((SUPER,), "KEY_A", "KEY_N")}
failed = []


def check(what, good):
    print(("ok      " if good else "FAILED  ") + what, flush=True)
    if not good:
        failed.append(what)


def soon(what, ready):
    try:
        wait(what, ready, 2)
        check(what, True)
    except AssertionError:
        check(f"{what} (now {panes()})", False)


def panes():
    """The screens the command center and the notifications are open on, or None."""
    center = None
    for view in ipc.call("window-rules/list-views"):
        if view["app-id"] == "lux-command-center" and view["mapped"] and view["geometry"]["x"] >= -400:
            center = view["output-name"]
    answer = subprocess.run(["gdbus", "call", "--session", "-d", NAME, "-o", f"/{NAME.replace('.', '/')}", "-m",
                             "org.gtk.Actions.Describe", "pane"], capture_output=True, text=True).stdout
    screen = answer.split("<'")[1].split("'")[0] if "<'" in answer else ""
    return center, screen or None


def press(held, name):
    for modifier in held:
        key(modifier, True)
    tap(name)
    for modifier in reversed(held):
        key(modifier, False)


def escape():
    """Once the pane has the keyboard, which it gets a moment after it says that it's open."""
    time.sleep(0.3)
    tap("KEY_ESC")


def stays(what, wanted):
    time.sleep(0.6)
    check(f"{what}{'' if panes() == wanted else f' (now {panes()})'}", panes() == wanted)


def write(name, text):
    os.makedirs(f"{CONFIG}/lux", exist_ok=True)
    with open(f"{CONFIG}/lux/{name}", "w") as file:
        file.write(text)


def settled(command, code):
    """Wayfire has the new keys. It reads its keymap again after every change of a setting, and
    then takes held keys like Super for let go: so not a key in the same moment."""
    wait(f"{code} for {command}", lambda: code in keys_of(command))
    time.sleep(1)


def keys_of(command):
    commands = ipc.call("wayfire/get-config-option", option="command/bindings")["value"]
    return str(next((entry for entry in commands if command in str(entry)), ""))


def try_mode(mode):
    held, center, notifications = KEYS[mode]
    say = lambda text: f"{mode}: {text}"
    write("keyboard.ini", f"[keyboard]\nmac-shortcuts={'true' if mode == 'mac' else 'false'}\n")
    settled("command-center", center)
    here, there = "HEADLESS-1", second
    ipc.call("stipc/move_cursor", x=400, y=300)
    open_window("app", x=100, y=100)
    before = len(told("app"))
    for name, code, wanted in (("command center", center, (here, None)), ("notifications", notifications, (None, here))):
        press(held, code)
        soon(say(f"opened: the {name}"), lambda: panes() == wanted)
        press(held, code)
        soon(say(f"closed with a second press: the {name}"), lambda: panes() == (None, None))
        press(held, code)
        soon(say(f"opened again: the {name}"), lambda: panes() == wanted)
        escape()
        soon(say(f"Escape closes the {name}: it has the keyboard"), lambda: panes() == (None, None))
    soon(say("the app has the keyboard back"), lambda: focused() == "app")
    codes = {"KEY_C": "46", "KEY_N": "49", "KEY_A": "30"}
    down = [line for line in told("app")[before:] if line in (f"down {codes[center]}", f"down {codes[notifications]}")]
    check(say("the app was told of neither key") + (f": {down}" if down else ""), not down)

    press(held, center)
    wait("the command center", lambda: panes() == (here, None))
    press(held, notifications)
    soon(say("the notifications take the command center's place"), lambda: panes() == (None, here))
    press(held, center)
    soon(say("and the other way round"), lambda: panes() == (here, None))
    press(held, center)
    wait("the end", lambda: panes() == (None, None))

    # Copying is still copying.
    wait("the app", lambda: focused() == "app")
    before = len(told("app"))
    press((CMD,) if mode == "mac" else (CTRL,), "KEY_C")
    time.sleep(0.2)
    check(say("copying still reaches the app"), f"down {codes['KEY_C']}" in told("app")[before:])
    stays(say("and opens nothing"), (None, None))

    # The screen in use is the other one.
    area = next(o for o in ipc.call("window-rules/list-outputs") if o["name"] == there)["geometry"]
    ipc.call("stipc/move_cursor", x=area["x"] + 300, y=area["y"] + 300)
    ipc.call("stipc/feed_button", combo="BTN_LEFT", mode="full")
    time.sleep(0.2)
    for name, code, wanted in (("command center", center, (there, None)), ("notifications", notifications, (None, there))):
        press(held, code)
        soon(say(f"opened on the second screen, in use: the {name}"), lambda: panes() == wanted)
        press(held, code)
        wait("the end", lambda: panes() == (None, None))
    ipc.call("stipc/move_cursor", x=400, y=300)
    ipc.call("stipc/feed_button", combo="BTN_LEFT", mode="full")
    wait("the app", lambda: focused() == "app")

    # A right click menu is open: the keyboard is the bar's.
    width = next(o for o in ipc.call("window-rules/list-outputs") if o["name"] == here)["geometry"]["width"]
    ipc.call("stipc/move_cursor", x=width - 187, y=15)
    ipc.call("stipc/feed_button", combo="BTN_RIGHT", mode="full")
    time.sleep(0.4)
    press(held, notifications)
    soon(say("a key over the bar's open menu"), lambda: panes() == (None, here))
    escape()
    soon(say("one Escape is enough: the menu is gone"), lambda: panes() == (None, None))

    locker = lock_screen()
    time.sleep(0.4)
    for code in (center, notifications):
        press(held, code)
        stays(say(f"nothing opens on the lock screen ({code})"), (None, None))
    unlock(locker)
    stays(say("nor after unlocking"), (None, None))
    press(held, center)
    soon(say("after unlocking the key works"), lambda: panes() == (here, None))
    press(held, center)
    wait("the end", lambda: panes() == (None, None))

    # Changed on the Shortcuts page.
    write("shortcuts.ini", "[shortcuts]\ncommand/command_center=<ctrl> <alt> KEY_B\ncommand/notifications=\n")
    settled("command-center", "KEY_B")
    press(held, center)
    press(held, notifications)
    stays(say("changed: the old keys do nothing"), (None, None))
    # Alt is Cmd with the shortcuts of a Mac, and the Windows key is Alt.
    press((CTRL, SUPER) if mode == "mac" else (CTRL, CMD), "KEY_B")
    soon(say("changed: the new one opens it"), lambda: panes() == (here, None))
    escape()
    os.remove(f"{CONFIG}/lux/shortcuts.ini")
    settled("command-center", center)
    press(held, notifications)
    soon(say("back to the usual ones"), lambda: panes() == (None, here))
    escape()
    wait("the end", lambda: panes() == (None, None))
    close_window("app")


# Wayfire has no folder of Lux's programs to look in here.
with open(WAYFIRE_INI) as file:
    lines = file.read()
with open(WAYFIRE_INI, "w") as file:
    file.write(lines.replace(" = lux-shell ", f" = {SHELL}/lux-shell "))
os.environ["WAYFIRE_CONFIG_FILE"] = WAYFIRE_INI
system = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address"], stdout=subprocess.PIPE, text=True)
os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = system.stdout.readline().strip()
ipc.call("wayfire/create-headless-output", width=1280, height=800)
second = next(o["name"] for o in ipc.call("window-rules/list-outputs") if o["name"] != "HEADLESS-1")
quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
running = [subprocess.Popen([f"{SHELL}/{name}"], **quiet) for name in ("lux-shell", "lux-notifications", "lux-bridge")]
try:
    wait("lux-shell's place", lambda: SHELL in keys_of("command-center"))
    # The panes are drawn once out of sight after the start.
    time.sleep(4.5)
    for mode in MODES:
        try:
            try_mode(mode)
        except AssertionError as error:
            check(f"{mode}: {error}", False)
        if "app" in programs:
            close_window("app")
    for process, name in zip(running, ("lux-shell", "lux-notifications", "lux-bridge")):
        check(f"{name} is still there", process.poll() is None)
finally:
    for process in [*running, system]:
        process.kill()
        process.wait()
print(f"{len(failed)} failed" if failed else "all fine")
sys.exit(bool(failed))
