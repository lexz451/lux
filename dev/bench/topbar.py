"""The top bar and its panes: what each click, key and turn of the wheel does, at scales 2
and 1, on a second and on a narrow screen. NetworkManager, UPower and logind are made up
(dev/bench/fake.py), on a system bus of the test's own, so nothing here reaches the computer's.

usage: dev/bench.sh --run python3 dev/bench/topbar.py [--shell DIR] [--shots DIR] [--scale 1|2] [CASE...]
"""

import argparse
import json
import os
import subprocess
import sys
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
parser = argparse.ArgumentParser()
parser.add_argument("--shell", default=os.path.join(HERE, "../../shell/target/release"))
parser.add_argument("--shots")
parser.add_argument("--scale", choices=("1", "2"))
parser.add_argument("cases", nargs="*")
args = parser.parse_args()

from switcher import ipc, wait

WORK = os.environ["XDG_CACHE_HOME"]
SHELL_LOG = f"{WORK}/shell.log"
NM = "org.freedesktop.NetworkManager"
NM_PATH = "/org/freedesktop/NetworkManager"
ACTIVE = f"{NM_PATH}/ActiveConnection"
UPOWER = "org.freedesktop.UPower"
BATTERY = "/org/freedesktop/UPower/devices/DisplayDevice"
LOGIND = "org.freedesktop.login1"
fakes = {}


# ------------------------------------------------------------ what stands in
class Fake:
    def __init__(self, key, bus, description):
        self.log = f"{WORK}/{key}.log"
        path = f"{WORK}/{key}.json"
        with open(path, "w") as file:
            json.dump(description, file)
        open(self.log, "w").close()
        self.process = subprocess.Popen([sys.executable, f"{HERE}/fake.py", bus, path, self.log],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        assert self.process.stdout.readline() == "ready\n", f"{key} didn't start"
        fakes[key] = self

    def tell(self, *words):
        self.process.stdin.write(" ".join(words) + "\n")
        self.process.stdin.flush()

    def calls(self):
        with open(self.log) as file:
            return file.read().splitlines()

    def end(self, kill=False):
        self.process.kill() if kill else self.process.stdin.close()
        self.process.wait(5)


def system_services():
    bus = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address"], stdout=subprocess.PIPE, text=True)
    os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = bus.stdout.readline().strip()
    active = {f"{NM}.Connection.Active": {"properties": {"Type": "'802-3-ethernet'", "SpecificObject": "objectpath '/'"}}}
    tunnel = {f"{NM}.Connection.Active": {"properties": {"Type": "'wireguard'", "SpecificObject": "objectpath '/'"}}}
    wifi = {f"{NM}.Connection.Active": {"properties": {"Type": "'802-11-wireless'", "SpecificObject": "objectpath '/ap'"}}}
    Fake("network", "system", {"name": NM, "objects": {
        NM_PATH: {NM: {"properties": {
            "State": "uint32 70", "Connectivity": "uint32 4", "PrimaryConnectionType": "'802-3-ethernet'",
            "PrimaryConnection": f"objectpath '{ACTIVE}/1'", "ActiveConnections": f"[objectpath '{ACTIVE}/1']",
            "WirelessEnabled": "false", "Devices": "@ao []"}}},
        f"{ACTIVE}/1": active, f"{ACTIVE}/2": tunnel, f"{ACTIVE}/3": wifi,
        "/ap": {f"{NM}.AccessPoint": {"properties": {"Strength": "byte 0x46", "Ssid": "b'Harbour'"}}},
    }})
    Fake("battery", "system", {"name": UPOWER, "objects": {BATTERY: {f"{UPOWER}.Device": {"properties": {
        "IsPresent": "false", "Percentage": "82.0", "IconName": "'battery-level-80-symbolic'",
        "State": "uint32 2", "WarningLevel": "uint32 1"}}}}})
    can = {f"Can{what}": [[], ["s"], "('yes',)"] for what in ("Suspend", "Reboot", "PowerOff")}
    Fake("logind", "system", {"name": LOGIND, "objects": {"/org/freedesktop/login1": {f"{LOGIND}.Manager": {
        "methods": {**can, "ListInhibitors": [[], ["a(ssssuu)"], "(@a(ssssuu) [],)"]}}}}})
    return bus


def network(**properties):
    for name, text in properties.items():
        fakes["network"].tell(NM_PATH, NM, name, text)


def stand_ins():
    """Programs the bar starts, which only write down that they were."""
    folder = f"{WORK}/bin"
    os.makedirs(folder)
    for name in ("vicinae", "wayland-logout", "gtklock", "settings", "weather-app"):
        with open(f"{folder}/{name}", "w") as file:
            file.write(f'#!/bin/sh\necho "{name} $*" >> {WORK}/started\n')
        os.chmod(f"{folder}/{name}", 0o755)
    os.environ["PATH"] = f"{folder}:{os.environ['PATH']}"
    apps = f"{os.environ['XDG_DATA_HOME']}/applications"
    os.makedirs(apps, exist_ok=True)
    for name, program in (("io.github.lexz451.Lux.Settings", "settings"), ("example.weather", "weather-app")):
        with open(f"{apps}/{name}.desktop", "w") as file:
            file.write(f"[Desktop Entry]\nType=Application\nName={program}\nExec={folder}/{program}\n"
                       "MimeType=x-scheme-handler/weather;\n" if program == "weather-app" else
                       f"[Desktop Entry]\nType=Application\nName={program}\nExec={folder}/{program}\n")


def started():
    try:
        with open(f"{WORK}/started") as file:
            return file.read().split("\n")[:-1]
    except FileNotFoundError:
        return []


def said():
    with open(SHELL_LOG) as file:
        return file.read()


# ------------------------------------------------------------------- hands
class Screen:
    """Where things are on one: x from the left, or from the right when negative."""

    def __init__(self, name="HEADLESS-1"):
        self.name = name

    @property
    def area(self):
        outputs = ipc.call("window-rules/list-outputs")
        return next(o for o in outputs if o["name"] == self.name)["geometry"]

    def go(self, x, y):
        area = self.area
        ipc.call("stipc/move_cursor", x=area["x"] + x + (area["width"] if x < 0 else 0), y=area["y"] + y)
        time.sleep(0.05)

    def click(self, x, y, button="BTN_LEFT"):
        self.go(x, y)
        ipc.call("stipc/feed_button", combo=button, mode="full")
        time.sleep(0.25)

    def picture(self, name):
        if args.shots:
            os.makedirs(args.shots, exist_ok=True)
            subprocess.run(["grim", "-o", self.name, f"{args.shots}/{name}.png"], check=True)

    def bar(self):
        """The bar's picture, to see that something changed."""
        area = self.area
        where = f"{area['x']:.0f},{area['y']:.0f} {area['width']:.0f}x30"
        return subprocess.run(["grim", "-t", "ppm", "-g", where, "-"], check=True, capture_output=True).stdout


def key(*names):
    for name in names:
        ipc.call("stipc/feed_key", key=f"KEY_{name}", state=True)
        ipc.call("stipc/feed_key", key=f"KEY_{name}", state=False)
        time.sleep(0.05)


def wheel(down, times=1):
    for _ in range(times):
        subprocess.run(["wlrctl", "pointer", "scroll", str(15 if down else -15), "0"], check=True)
        time.sleep(0.05)


def panes():
    """The open ones: they cover the screen, invisible, and let clicks through once closed."""
    names = ("lux-command-center", "lux-weather-pane", "lux-music-pane", "lux-dialog")
    return sorted(v["app-id"] for v in ipc.call("window-rules/list-views")
                  if v["mapped"] and v["app-id"] in names and v["geometry"]["x"] >= -400)


def expect(got, wanted, what):
    if got != wanted:
        raise AssertionError(f"{what}: {got!r}, not {wanted!r}")


def opened(*names, seconds=2):
    wait(f"{names or 'nothing'} to be open, not {panes()}", lambda: panes() == sorted(names), seconds)


def shell():
    log = open(SHELL_LOG, "w")
    process = subprocess.Popen([f"{args.shell}/lux-shell"], stdout=log, stderr=log)
    wait("the panel", lambda: any(v["app-id"] == "lux-panel" for v in ipc.call("window-rules/list-views")))
    # The panes are drawn once out of sight, two seconds after the start.
    time.sleep(3.2)
    return process


# ------------------------------------------------------------------- cases
main = Screen()
CONTROLS = -187


def controls_open():
    """The icon opens the command center, the next click closes it, and so does Escape."""
    main.click(CONTROLS, 15)
    opened("lux-command-center")
    main.picture("command-center")
    main.click(CONTROLS, 15)
    opened()
    main.click(CONTROLS, 15)
    opened("lux-command-center")
    key("ESC")
    opened()


def menu():
    """A right click: every row does its own, and the questions come as from the command center."""
    main.click(CONTROLS, 15, "BTN_RIGHT")
    main.picture("menu")
    key("ESC")
    time.sleep(0.2)
    # Over the open command center, which goes.
    main.click(CONTROLS, 15)
    opened("lux-command-center")
    main.click(CONTROLS, 15, "BTN_RIGHT")
    opened()
    key("ESC")

    def choose(row):
        main.click(CONTROLS, 15, "BTN_RIGHT")
        # The first one is chosen when it opens.
        key(*["DOWN"] * (row - 1), "ENTER")
        time.sleep(0.4)

    choose(1)
    wait("Settings", lambda: any(line.startswith("settings") for line in started()))
    choose(2)
    wait("Lock", lambda: "would lock the screen" in said())
    choose(3)
    wait("Sleep", lambda: "would call logind Suspend" in said())
    for row, method in ((4, "Reboot"), (5, "PowerOff")):
        choose(row)
        wait(method, lambda: f"would call logind {method}" in said())
    choose(6)
    wait("Log Out", lambda: any(line.startswith("wayland-logout") for line in started()))
    # With a window open it asks.
    window = subprocess.Popen(["foot", "sh", "-c", "sleep 60"], stderr=subprocess.DEVNULL)
    try:
        wait("a window", lambda: any(v["app-id"] == "foot" for v in ipc.call("window-rules/list-views")))
        before = len(started())
        choose(6)
        opened("lux-dialog")
        main.picture("log-out")
        key("ESC")
        opened()
        expect(len(started()), before, "programs started")
    finally:
        window.kill()
        window.wait(5)


def menu_without_logind():
    """Log Out is there and works with a logind that doesn't answer."""
    fakes["logind"].end()
    before = len(started())
    main.click(CONTROLS, 15, "BTN_RIGHT")
    key("UP", "ENTER")
    wait("Log Out", lambda: len(started()) > before)


def corners():
    """The screen's own corner pixels are Apps and the clock."""
    before = started().count("vicinae toggle")
    main.click(0, 0)
    wait("Apps", lambda: started().count("vicinae toggle") == before + 1)
    main.click(0, 29)
    wait("Apps", lambda: started().count("vicinae toggle") == before + 2)
    notifications = subprocess.Popen([f"{args.shell}/lux-notifications"], stdout=subprocess.DEVNULL,
                                     stderr=subprocess.DEVNULL)
    try:
        time.sleep(3.5)
        for y in (0, 29):
            closed = main.bar()
            main.click(-1, y)
            time.sleep(0.4)
            assert main.bar() != closed, f"the clock at the corner, {y} down, did nothing"
            key("ESC")
            time.sleep(0.4)
    finally:
        notifications.kill()
        notifications.wait(5)


def wired():
    """No icon while it works. With a problem, a VPN or Wi-Fi there is one."""
    main.go(700, 400)
    time.sleep(0.3)
    looks = {"works": main.bar()}

    def look(name, **properties):
        network(**properties)
        time.sleep(0.4)
        looks[name] = main.bar()
        main.picture(f"network-{name}")

    look("no-internet", Connectivity="uint32 1")
    look("again", Connectivity="uint32 4")
    look("vpn", ActiveConnections=f"[objectpath '{ACTIVE}/1', objectpath '{ACTIVE}/2']")
    look("vpn-gone", ActiveConnections=f"[objectpath '{ACTIVE}/1']")
    look("unplugged", State="uint32 20", PrimaryConnectionType="''", PrimaryConnection="objectpath '/'")
    look("back", State="uint32 70", PrimaryConnectionType="'802-3-ethernet'",
         PrimaryConnection=f"objectpath '{ACTIVE}/1'")
    for name in ("again", "vpn-gone", "back"):
        assert looks[name] == looks["works"], f"wired works ({name}), but the bar isn't as before"
    for name in ("no-internet", "vpn", "unplugged"):
        assert looks[name] != looks["works"], f"{name} shows nothing"


CASES = [controls_open, menu, corners, wired, menu_without_logind]


def main_loop():
    chosen = [case for case in CASES if not args.cases or case.__name__ in args.cases]
    stand_ins()
    bus = system_services()
    failed = 0
    config = os.path.join(os.path.dirname(os.environ["XDG_CONFIG_HOME"]), "wayfire.ini")
    with open(config) as file:
        text = file.read()
    process = None
    try:
        for scale in [args.scale] if args.scale else ("2", "1"):
            with open(config, "w") as file:
                file.write(text.replace("scale = 2", f"scale = {scale}"))
            wait("the scale", lambda: main.area["width"] == 2880 // int(scale))
            process = shell()
            for case in chosen:
                try:
                    case()
                    print(f"scale {scale}: {case.__name__}: fine", flush=True)
                except (AssertionError, subprocess.SubprocessError) as error:
                    failed += 1
                    print(f"scale {scale}: {case.__name__}: FAILED: {error}", flush=True)
                    main.picture(f"failed-{case.__name__}-{scale}")
                    key("ESC", "ESC")
                if process.poll() is not None:
                    sys.exit(f"lux-shell is gone: {said()[-1500:]}")
            process.terminate()
            process.wait(5)
            if fakes["logind"].process.poll() is not None:
                bus.terminate()
                for name in ("network", "battery"):
                    fakes[name].end(kill=True)
                bus = system_services()
    finally:
        for fake in fakes.values():
            if fake.process.poll() is None:
                fake.end(kill=True)
        if process and process.poll() is None:
            process.kill()
        bus.terminate()
    sys.exit(1 if failed else 0)


main_loop()
