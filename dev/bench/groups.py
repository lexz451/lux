"""Stacks of notifications in the pane (shell/src/notifications): how evenly the pictures come
while one opens and closes, with many in it, and what it looks like. Also that the cards' small
buttons leave the pane open. Nothing else should be busy then.

usage: dev/bench.sh --run python3 dev/bench/groups.py DIR [--shots DIR] [--no-glass]

DIR has the shell's programs, shell/target/debug for one. About 30 seconds.
"""

import argparse
import os
import statistics
import subprocess
import sys
import time

sys.dont_write_bytecode = True
from switcher import ipc, plugins, wait

parser = argparse.ArgumentParser()
parser.add_argument("dir")
parser.add_argument("--shots")
parser.add_argument("--no-glass", action="store_true", help="without the compositor's blur, to see what it costs")
args = parser.parse_args()
assert "/tmp/" in os.environ["DBUS_SESSION_BUS_ADDRESS"], "not in dev/bench.sh"
ROUNDS = 3
NAME = "io.github.lexz451.Lux.Notifications"


def notify(app, title, body, icon="org.gnome.TextEditor"):
    subprocess.run(["gdbus", "call", "--session", "--dest", "org.freedesktop.Notifications", "--object-path",
                    "/org/freedesktop/Notifications", "--method", "org.freedesktop.Notifications.Notify",
                    app, "0", icon, title, body, "['open', 'Open', 'later', 'Later']", "{}", "0"],
                   check=True, stdout=subprocess.DEVNULL)


def click(x, y):
    subprocess.run(["wlrctl", "pointer", "move", "-3000", "-3000"], check=True)
    subprocess.run(["wlrctl", "pointer", "move", str(x), str(y)], check=True)
    time.sleep(0.3)
    ipc.call("bench/changes")
    ipc.call("bench/read")
    subprocess.run(["wlrctl", "pointer", "click"], check=True)


def pane():
    subprocess.run(["gdbus", "call", "--session", "--dest", NAME, "--object-path", "/" + NAME.replace(".", "/"),
                    "--method", "org.gtk.Actions.Activate", "pane", "[<'HEADLESS-1'>]", "{}"],
                   check=True, stdout=subprocess.DEVNULL)


def picture(name):
    if args.shots:
        os.makedirs(args.shots, exist_ok=True)
        subprocess.run(["grim", "-g", "1030,0 410x900", f"{args.shots}/{name}.png"], check=True)


def animation(name):
    """The times of the pictures after a click, and how long the longest stood still."""
    if args.shots:
        for i in range(12):
            subprocess.run(["grim", "-g", "1030,0 410x900", "-t", "ppm", f"{args.shots}/{name}-{i}.ppm"], check=True)
    time.sleep(0.8)
    times = ipc.call("bench/changes")["times"]
    cost = ipc.call("bench/read")
    # The button under the pointer changes first.
    gaps = [b - a for a, b in zip(times, times[1:]) if b - a < 400]
    return times, max(gaps, default=0), cost


failed = []


def check(what, good):
    print(("ok      " if good else "FAILED  ") + what, flush=True)
    if not good:
        failed.append(what)


def is_open():
    return "HEADLESS-1" in subprocess.run(
        ["gdbus", "call", "--session", "--dest", NAME, "--object-path", "/" + NAME.replace(".", "/"),
         "--method", "org.gtk.Actions.Describe", "pane"], capture_output=True, text=True, check=True).stdout


def buttons():
    """A click on a card's small buttons is one in the pane, not beside it."""
    for name, place, stays in (("a card's button to expand", (1373, 62), True), ("one in the open stack", (1373, 118), True),
                               ("one to close", (1403, 118), True), ("a place beside the cards", (1044, 700), False)):
        click(*place)
        time.sleep(0.6)
        picture(name.replace(" ", "-"))
        check(f"{name}: the pane {'stays open' if stays else 'closes'}", is_open() == stays)
        if not is_open():
            pane()
            time.sleep(0.6)


def main():
    if args.no_glass:
        plugins(lambda now: " ".join(name for name in now.split() if name not in ("blur", "lux-glass")))
    programs = [subprocess.Popen(command, stdout=subprocess.DEVNULL) for command in
                ([f"{os.environ['XDG_CACHE_HOME']}/../window", "1440", "900", "still"], [f"{args.dir}/lux-notifications"])]
    try:
        wait("lux-notifications", lambda: "true" in subprocess.run(
            ["gdbus", "call", "--session", "--dest", "org.freedesktop.DBus", "--object-path", "/", "--method",
             "org.freedesktop.DBus.NameHasOwner", "org.freedesktop.Notifications"], capture_output=True, text=True).stdout)
        time.sleep(3)
        for i in range(3):
            notify("Calendar", f"Meeting {i}", "In ten minutes", "org.gnome.Calendar")
        for i in range(12):
            notify("Mail", f"Message {i}", "Some text that is long enough for more than one line of it, as mails have, and then some", "org.gnome.Loupe")
        time.sleep(7)
        pane()
        time.sleep(1.5)
        picture("stacked")
        results = {"open": [], "close": []}
        for round_ in range(ROUNDS):
            for name, place in (("open", (1200, 80)), ("close", (1320, 60))):
                click(*place)
                results[name].append(animation(name) if not (args.shots and round_) else None)
                if not round_:
                    picture(f"{name}-done")
        buttons()
        for name, rounds in results.items():
            for times, longest, cost in filter(None, rounds):
                if not times:
                    print(name, 'nothing moved')
                    continue
                print(f"{name:6} first {times[0]:5.0f}  last {times[-1]:5.0f}  pictures {len(times):3}  longest {longest:5.1f} ms"
                      f"  gpu {cost['gpu']:.2f}  all {[round(b - a) for a, b in zip(times, times[1:])]}")
        # The first time also gets shaders ready. The movement takes 250 ms, and what comes
        # after it is a last picture, and the scrollbar going away.
        for name, rounds in results.items():
            for times, *_ in filter(None, rounds[1:]):
                pictures = [time for time in times if time - times[0] < 240]
                longest = max(b - a for a, b in zip(pictures, pictures[1:])) if len(pictures) > 1 else 999
                check(f"{name}: no picture stands still for long ({longest:.0f} ms)", longest < 25 and times[0] < 100)
    finally:
        for program in programs:
            program.terminate()
    sys.exit(f"{len(failed)} failed" if failed else 0)


main()
