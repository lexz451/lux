"""The tray icon of a Windows program in the panel (apps/build-xembsni.sh, the plugin lux-x11-menus): that it
comes and goes, that its clicks arrive, that its menu opens under it and closes again, and that none of
this takes the keyboard from the window someone types in.

usage: dev/bench.sh --xwayland --shell shell/target/debug --run python3 dev/bench/x11-tray.py shell/target/debug [--shots DIR]

About 35 seconds. It takes the host's Wine, with a folder of its own, and needs mingw64-gcc in the toolbox.
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import time

from switcher import ipc

parser = argparse.ArgumentParser()
parser.add_argument("shell")
parser.add_argument("--shots")
parser.add_argument("--bridge", default="apps/build/prefix/bin/xembsni")
args = parser.parse_args()

HERE = os.path.dirname(os.path.abspath(__file__))
WINE = "/run/host/usr/bin/wine"
MINGW = "x86_64-w64-mingw32-gcc"
PANEL = 30
failed = []


def check(what, good, came=""):
    print(("ok      " if good else "FAILED  ") + what + (f" ({came})" if not good and came != "" else ""), flush=True)
    if not good:
        failed.append(what)


def soon(ask, seconds=2.0):
    end = time.monotonic() + seconds
    while not (answer := ask()) and time.monotonic() < end:
        time.sleep(0.05)
    return answer


def move(x, y):
    # In two steps: Xwayland takes the first one in a window for a longer one.
    ipc.call("stipc/move_cursor", x=x - 1, y=y)
    time.sleep(0.1)
    ipc.call("stipc/move_cursor", x=x, y=y)
    time.sleep(0.1)


def click(x, y, button="BTN_LEFT"):
    move(x, y)
    ipc.call("stipc/feed_button", combo=button, mode="full")


def key(name):
    ipc.call("stipc/feed_key", key=name, state=True)
    ipc.call("stipc/feed_key", key=name, state=False)
    time.sleep(0.05)


def picture(name):
    if args.shots:
        os.makedirs(args.shots, exist_ok=True)
        subprocess.run(["grim", os.path.join(args.shots, name + ".png")], check=True)


def icon():
    """The middle of the program's icon in the panel, by its blue; the panel has none else."""
    data = subprocess.run(["grim", "-s", "1", "-t", "ppm", "-g", f"720,0 720x{PANEL}", "-"], capture_output=True, check=True).stdout
    pixels = data.split(b"\n", 3)[3]
    found = [at // 3 % 720 for at in range(0, len(pixels) - 2, 3)
             if pixels[at + 2] > 150 and pixels[at + 2] > pixels[at] + 60]
    return 720 + sum(found) // len(found) if len(found) > 40 else None


def windows(name):
    return [view for view in ipc.call("window-rules/list-views") if view["mapped"] and view["app-id"] == name]


def main(folder):
    program, output, typed = (os.path.join(folder, name) for name in ("tray-icon.exe", "output", "typed"))
    subprocess.run([MINGW, os.path.join(HERE, "tray-icon.c"), "-o", program, "-lgdi32"], check=True)
    # Without Mono and Gecko, which it would ask to download, and without entries in menus.
    environment = dict(os.environ, WINEPREFIX=os.path.join(folder, "prefix"), WINEDEBUG="-all",
                       WINEDLLOVERRIDES="mscoree=;mshtml=;winemenubuilder.exe=")
    quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
    programs = []

    def start(*command, **more):
        programs.append(subprocess.Popen(command, **{**quiet, **more}))
        return programs[-1]

    def lines():
        with open(output) as file:
            return file.read().splitlines()

    def types(letter):
        with open(typed) as file:
            before = file.read()
        key("KEY_" + letter.upper())
        key("KEY_ENTER")

        def came():
            with open(typed) as file:
                return file.read()[len(before):] == letter + "\n"
        return bool(soon(came))

    def menu():
        """Opens the menu, and says where it is."""
        click(place, PANEL // 2, "BTN_RIGHT")
        soon(lambda: windows("tray-icon.exe"))
        # It grows while it opens.
        time.sleep(0.4)
        found = windows("tray-icon.exe")
        return found[0]["geometry"] if found else None

    try:
        start(os.path.join(args.shell, "lux-shell"))
        start(args.bridge)
        start("foot", "sh", "-c", f"stty -echo; exec cat > {typed}")
        soon(lambda: windows("foot") and os.path.exists(typed), 5)
        time.sleep(0.5)
        check("typing works to begin with", types("a"))
        open(output, "w").close()
        start(WINE, program, "Z:" + output.replace("/", "\\"), env=environment)
        soon(lambda: lines(), 40)
        place = soon(icon, 5)
        check("the icon comes", place)
        picture("icon")
        if not place:
            return
        check("typing goes on when it has come", types("b"))

        click(place, PANEL // 2)
        check("a click arrives", soon(lambda: lines()[-1] == "left"), lines())
        at = menu()
        picture("menu")
        check("the menu opens under the icon", at and place - 40 < at["x"] <= place and PANEL <= at["y"] < PANEL + 5, at)
        if not at:
            return
        click(at["x"] + 40, at["y"] + 28)
        check("what is picked there arrives", soon(lambda: lines()[-1] == "picked 2"), lines())
        check("typing goes on after it", types("c"))

        window = windows("foot")[0]["geometry"]
        inside = (window["x"] + window["width"] // 2, window["y"] + window["height"] // 2)
        for name, close in (
            ("a click in a window", lambda: click(*inside)),
            ("a click on the desktop", lambda: click(20, 880)),
            ("a click on the panel", lambda: click(500, PANEL // 2)),
            ("Escape", lambda: key("KEY_ESC")),
        ):
            opened, lefts = menu(), lines().count("left")
            close()
            gone = soon(lambda: not windows("tray-icon.exe"))
            check(f"{name} closes the menu", opened and gone and soon(lambda: lines()[-1] == "picked 0"), lines()[-2:])
            check(f"{name} is nothing else to the program", lines().count("left") == lefts)
            if name != "a click on the desktop":
                check(f"typing goes on after {name}", types("d"))
            else:
                click(*inside)

        subprocess.run([f"{WINE}server", "-k"], env=environment)
        check("the icon goes with the program", soon(lambda: not icon(), 5))
    finally:
        subprocess.run([f"{WINE}server", "-k"], env=environment)
        for process in reversed(programs):
            process.terminate()
            process.wait(10)


if not (os.access(WINE, os.X_OK) and shutil.which(MINGW)):
    sys.exit("x11-tray: the host has no Wine, or mingw64-gcc is missing")
with tempfile.TemporaryDirectory() as folder:
    main(folder)
sys.exit(f"{len(failed)} failed" if failed else 0)
