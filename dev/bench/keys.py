"""What apps are told of Shift, Ctrl, Alt and Cmd around a drag, and when one of Wayfire's
options changes while they're held: no key may stay down for an app, go up that it wasn't told of,
or go down twice. With the shortcuts of a Mac (compositor/plugins/lux-mac-keys) and without.

usage: dev/bench.sh --xwayland --run python3 dev/bench/keys.py [--without] [CASE...]

--without takes lux-mac-keys off the list of plugins, to see what Wayfire does by itself.
Without --xwayland there are no X11 programs.
"""

import os
import subprocess
import sys
import time

sys.dont_write_bytecode = True
import switcher
from switcher import find, focused, ipc, key, open_window, tap, told, wait

KEYS = {"Shift": "KEY_LEFTSHIFT", "Ctrl": "KEY_LEFTCTRL", "Alt": "KEY_LEFTALT", "Windows key": "KEY_LEFTMETA"}
CODES = ("42", "29", "56", "125")
failed = []


def button(mode):
    ipc.call("stipc/feed_button", combo="BTN_LEFT", mode=mode)


def move(x, y):
    ipc.call("stipc/move_cursor", x=x, y=y)


def wrong(name):
    """What doesn't add up in what the app was told, with all keys up now."""
    down, unsaid = set(), set()
    problems = []
    modifiers = "0"
    for line in told(name):
        what, *rest = line.split()
        if what in ("enter", "leave"):
            down, modifiers = set(rest), "0"
            unsaid = set(CODES) if name == "x11" and what == "enter" else set()
        elif what == "down":
            if rest[0] in down:
                problems.append(f"{rest[0]} down twice")
            down.add(rest[0])
            unsaid.discard(rest[0])
        elif what == "up":
            # Xwayland doesn't say what is held as the focus comes, with or without a drag.
            if rest[0] in unsaid:
                unsaid.discard(rest[0])
            elif rest[0] not in down:
                problems.append(f"{rest[0]} up without down")
            down.discard(rest[0])
        elif what == "modifiers":
            modifiers = rest[0]
    problems += [f"{code} stays down" for code in down]
    if modifiers != "0":
        problems.append(f"modifiers {modifiers} stay")
    return problems


def forget():
    """Each check begins with a fresh page."""
    for name in switcher.programs:
        open(f"{os.environ['XDG_CACHE_HOME']}/{name}.told", "w").close()


def check(what):
    time.sleep(0.03)
    problems = [f"{name}: {', '.join(wrong(name))}" for name in switcher.programs if wrong(name)]
    if problems:
        failed.append(what)
        print(f"  FAILED: {what}: {'; '.join(problems)}", flush=True)


def focus(name):
    ipc.call("window-rules/focus-view", id=find(name)["id"])
    wait(f"the focus on {name}", lambda: focused() == name, 2)


WHEN = {"held before, let go during it": (True, True), "held all the time": (True, False),
        "pressed during it": (False, False), "only during it": (False, True)}
WHERE = {"within one window": (900, 300), "to another": (200, 200), "to nowhere": (700, 800),
         "to another, which gets the focus": (200, 200)}


def drags(source="source", wheres=WHERE, target="target"):
    for where, (x, y) in wheres.items():
        for when, (before, during) in WHEN.items():
            for name, code in KEYS.items():
                focus(source)
                move(800, 200)
                time.sleep(0.01)
                forget()
                if before:
                    key(code, True)
                button("press")
                wait("the drag", lambda: "drags" in told(source), 1)
                move(820, 220)
                move(x, y)
                if not before:
                    key(code, True)
                if "focus" in where:
                    focus(target)
                if during:
                    key(code, False)
                button("release")
                time.sleep(0.02)
                if not during:
                    key(code, False)
                check(f"{name} {when}, a drag {where}")


def escape():
    """It doesn't end a Wayland drag, and no app hears of it. One key after another."""
    for name, code in KEYS.items():
        focus("source")
        move(800, 200)
        forget()
        button("press")
        wait("the drag", lambda: "drags" in told("source"), 1)
        move(820, 220)
        key(code, True)
        tap("KEY_ESC")
        key("KEY_ESC", True)
        button("release")
        time.sleep(0.02)
        key("KEY_ESC", False)
        key(code, False)
        check(f"{name} and Escape during a drag")


def typing():
    """After a drag with Cmd held, Cmd+C is still one press of C with Ctrl. A plain key held, too."""
    for name, code in [*KEYS.items(), ("B", "KEY_B")]:
        focus("source")
        move(800, 200)
        forget()
        button("press")
        wait("the drag", lambda: "drags" in told("source"), 1)
        move(820, 220)
        key(code, True)
        button("release")
        time.sleep(0.02)
        before = len(told("source"))
        tap("KEY_X")
        key(code, False)
        time.sleep(0.02)
        lines = told("source")[before:]
        if name != "Windows key" and name != "Alt" and [lines.count("down 45"), lines.count("up 45")] != [1, 1]:
            failed.append("typing")
            print(f"  FAILED: {name}+X after a drag: {lines}")
        check(f"{name}+X after a drag")


def options():
    """Any option, as a change of one in Settings: Wayfire takes no modifier for held then."""
    for name, code in KEYS.items():
        for then in ("", ", and another window gets the focus"):
            focus("source")
            forget()
            key(code, True)
            ipc.call("wayfire/set-config-options", **{"lux-switcher/delay": 150})
            time.sleep(0.05)
            if then:
                focus("target")
            key(code, False)
            check(f"{name} held while an option changes{then}")
            forget()
            key(code, True)
            tap("KEY_X")
            key(code, False)
            check(f"{name}+X after that")


def x11():
    if not os.environ.get("DISPLAY"):
        print("  X11: not tried without --xwayland")
        return
    with switcher.open_log("x11") as file:
        switcher.programs["x11"] = subprocess.Popen(
            [switcher.build("x11-client", libraries=("-lxcb",)), "x11"], stdout=file)
    wait("the X11 window", lambda: find("x11"), 10)
    ipc.call("window-rules/configure-view", id=find("x11")["id"], geometry={"x": 750, "y": 50, "width": 600, "height": 400})
    time.sleep(0.3)
    drags("x11")
    for name, code in KEYS.items():
        focus("x11")
        move(800, 200)
        forget()
        button("press")
        wait("the drag", lambda: "drags" in told("x11"), 1)
        key(code, True)
        tap("KEY_ESC")
        button("release")
        key(code, False)
        check(f"{name}, an X11 drag that Escape ends")
    # From a Wayland window to this one.
    program = switcher.programs.pop("target")
    program.kill()
    program.wait()
    ipc.call("window-rules/configure-view", id=find("x11")["id"], geometry={"x": 50, "y": 50, "width": 600, "height": 400})
    time.sleep(0.2)
    drags(wheres={"to an X11 window": (200, 200), "to an X11 window, which gets the focus": (200, 200)}, target="x11")


CASES = [drags, escape, typing, options, x11]


def main():
    wanted = [name for name in sys.argv[1:] if name != "--without"]
    without = "--without" in sys.argv
    if without:
        switcher.plugins(lambda now: now.replace("lux-mac-keys", ""))
        time.sleep(0.5)
    for mac in ("false",) if without else ("true", "false"):
        if not without:
            ipc.call("wayfire/set-config-options", **{"lux-mac-keys/enabled": mac})
        for case in CASES:
            if wanted and case.__name__ not in wanted:
                continue
            open_window("target", "target", 50, 50)
            open_window("source", "source", 750, 50, drags=True)
            time.sleep(0.4)
            count = len(failed)
            case()
            how = "without lux-mac-keys" if without else f"Mac shortcuts {'on' if mac == 'true' else 'off'}"
            print(f"{how}: {case.__name__}: {len(failed) - count or 'none'} failed", flush=True)
            for name in KEYS.values():
                key(name, False)
            switcher.clean_up()
    if failed:
        sys.exit(f"keys: {len(failed)} failed")
    print("keys: all fine, and Wayfire is still there")


try:
    main()
finally:
    for process in switcher.programs.values():
        process.kill()
