"""The top bar and its panes: what each click, key and turn of the wheel does, at scales 2
and 1, on a second and on a narrow screen. NetworkManager, UPower and logind are made up
(dev/bench/fake.py), on a system bus of the test's own, so nothing here reaches the computer's.

usage: dev/bench.sh --run python3 dev/bench/topbar.py [--shell DIR] [--shots DIR] [--scale 1|2] [CASE...]
"""

import argparse
import calendar
import json
import os
import shutil
import signal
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
# How long something paused stays in the bar here, in seconds.
PAUSED_FOR = 5
os.environ["LUX_MUSIC_PAUSED_FOR"] = str(PAUSED_FOR)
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


    with open(f"{os.environ['XDG_CONFIG_HOME']}/mimeapps.list", "w") as file:
        file.write("[Default Applications]\nx-scheme-handler/weather=example.weather.desktop\n")


def look():
    """Lux's style, fonts and symbols, if theme/generate.py and theme/build-symbols.sh made
    them: for the pictures."""
    made = os.path.join(HERE, "../../theme/build")
    if not os.path.isdir(made):
        return
    config, data = os.environ["XDG_CONFIG_HOME"], os.environ["XDG_DATA_HOME"]
    shutil.copytree(f"{made}/gtk-4.0", f"{config}/gtk-4.0")
    shutil.copytree(f"{made}/fontconfig", f"{config}/fontconfig/conf.d")
    symbols = f"{made}/icons/Tiles"
    if os.path.isdir(symbols):
        shutil.copytree(symbols, f"{data}/icons/Tiles", symlinks=True)
    schemas = f"{data}/glib-2.0/schemas"
    os.makedirs(schemas)
    names = ("enums.xml", "interface.gschema.xml", "wm.preferences.gschema.xml", "background.gschema.xml")
    for path in [*(f"/usr/share/glib-2.0/schemas/org.gnome.desktop.{name}" for name in names),
                 f"{made}/gschema/22_lux-fonts.gschema.override",
                 *([f"{made}/gschema/23_lux-icons.gschema.override"] if os.path.isdir(symbols) else []),
                 f"{HERE}/../../session/20_lux.gschema.override"]:
        shutil.copy(path, schemas)
    subprocess.run(["glib-compile-schemas", schemas], check=True, stderr=subprocess.DEVNULL)
    if not os.path.isdir(symbols):
        return
    # GTK asks the settings portal for the icon theme, whose GTK part needs the display.
    os.makedirs(f"{config}/xdg-desktop-portal")
    with open(f"{config}/xdg-desktop-portal/lux-portals.conf", "w") as file:
        file.write("[preferred]\ndefault=gtk\n")
    subprocess.run(["dbus-update-activation-environment", "WAYLAND_DISPLAY"], check=True)
    ask = ["gdbus", "call", "--session", "--dest", "org.freedesktop.portal.Desktop", "--object-path",
           "/org/freedesktop/portal/desktop", "--method", "org.freedesktop.portal.Settings.ReadOne",
           "org.gnome.desktop.interface", "icon-theme"]
    wait("the portal", lambda: subprocess.run(ask, capture_output=True).returncode == 0, 15)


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

    def bar(self, clock=False):
        """The bar's picture, to see that something changed. The clock does so by itself."""
        area = self.area
        where = f"{area['x']:.0f},{area['y']:.0f} {area['width'] - (0 if clock else 165):.0f}x30"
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
    names = ("lux-command-center", "lux-weather-pane", "lux-music-pane", "lux-agents-pane", "lux-dialog")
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
# In the command center: the arrow of the Bluetooth tile, and a button in its list. The slider for
# the brightness is above them on a computer that has one, as a laptop.
SLIDER = 40 if os.path.isdir("/sys/class/backlight") and os.listdir("/sys/class/backlight") else 0
BLUETOOTH_ARROW = (-32, 114 + SLIDER)
CANCEL_NOISE = (-60, 234 + SLIDER)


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
            closed = main.bar(clock=True)
            main.click(-1, y)
            time.sleep(0.4)
            assert main.bar(clock=True) != closed, f"the clock at the corner, {y} down, did nothing"
            key("ESC")
            time.sleep(0.4)
    finally:
        notifications.kill()
        notifications.wait(5)


def day_weather():
    """The weather in the calendar: on the days ahead, and beside the chosen day's name, with and
    without events. A click there opens the weather app."""
    weather = weather_service()
    # Weeks are 28 high, and start on Sunday here.
    weeks = calendar.Calendar(6).monthdatescalendar(*time.localtime()[:2])
    beside = (-45, 177 + 28 * len(weeks))
    kinds = {"methods": {"List": [["x", "x"], ["a(sssxxbi)"], "([('1', 'Dentist', '', int64 %d, int64 %d, false, 10)],)"
                                  % (time.mktime((*time.localtime()[:3], 15, 0, 0, 0, 0, -1)),
                                     time.mktime((*time.localtime()[:3], 16, 0, 0, 0, 0, -1)))]}}
    events = None
    notifications = subprocess.Popen([f"{args.shell}/lux-notifications"], stdout=subprocess.DEVNULL,
                                     stderr=subprocess.DEVNULL)
    try:
        time.sleep(3.5)
        for with_events in (False, True):
            name = "events" if with_events else "alone"
            if with_events:
                events = Fake("events", "session", {"name": "io.github.lexz451.Lux.Events", "objects": {
                    "/io/github/lexz451/Lux/Events": {"io.github.lexz451.Lux.Events": kinds}}})
                time.sleep(0.5)
            main.click(-60, 15)
            time.sleep(0.6)
            main.picture(f"calendar-{name}")
            key("RIGHT")
            time.sleep(0.3)
            main.picture(f"calendar-{name}-tomorrow")
            key("LEFT", "LEFT")
            time.sleep(0.3)
            main.picture(f"calendar-{name}-yesterday")
            before = len(started())
            main.click(*beside)
            time.sleep(0.3)
            expect(started()[before:], [], "programs started from a day without weather")
            key("ESC")
            time.sleep(0.5)
            main.click(-60, 15)
            time.sleep(0.6)
            main.click(*beside)
            wait("the weather app", lambda: started()[before:] == ["weather-app "])
            time.sleep(0.5)
    finally:
        notifications.kill()
        notifications.wait(5)
        weather.end(kill=True)
        if events:
            events.end(kill=True)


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


# Midnight in UTC, as lux-weather has it.
TODAY = calendar.timegm((*time.localtime()[:3], 0, 0, 0))


def weather_state(now=True, hours=6, days=5, source='Data from the <a href="https://example.org">Example Institute</a>.'):
    icons = ["few-clouds", "clear", "clear", "overcast", "showers", "showers", "snow"]
    symbol = lambda at: f"'weather-{icons[at % 7]}-symbolic'"
    first = f"(54, 51, {symbol(0)}, 'Partly cloudy')" if now else ""
    of_hours = ", ".join(f"({(13 + at) % 24}, {[55, 57, 57, 55, 52, 50][at % 6]}, {symbol(at + 1)}, 'Some weather')"
                         for at in range(hours))
    of_days = ", ".join(f"(int64 {TODAY + 86400 * at}, {high}, {low}, {symbol(at)}, 'Some weather')"
                        for at, (low, high) in enumerate([(46, 57), (43, 51), (41, 50), (38, 54), (-12, 104)][:days]))
    return (f"(@a(iiss) [{first}], @a(iiss) [{of_hours}], @a(xiiss) [{of_days}], "
            f"'Rivermouth', {json.dumps(source)})")


def weather_service(**what):
    """lux-weather, as the panel sees it: the state of a GApplication's action."""
    state = weather_state(**what)
    return Fake("weather", "session", {"name": "io.github.lexz451.Lux.Weather", "objects": {
        "/io/github/lexz451/Lux/Weather": {"org.gtk.Actions": {"methods": {"DescribeAll": [
            [], ["a{s(bgav)}"], "({'weather': (true, signature '', [<%s>])},)" % state]}}}}})


def ini(text):
    folder = f"{os.environ['XDG_CONFIG_HOME']}/lux"
    os.makedirs(folder, exist_ok=True)
    with open(f"{folder}/panel.ini", "w") as file:
        file.write(text)
    time.sleep(1.2)


WEATHER = -243


def weather():
    """Its pane: opened, closed, one at a time, with less to show, without an app, left out."""
    main.go(700, 400)
    time.sleep(0.3)
    without = main.bar()
    service = weather_service()
    try:
        time.sleep(0.4)
        there = main.bar()
        assert there != without, "no weather in the bar"
        main.click(WEATHER, 15)
        opened("lux-weather-pane")
        time.sleep(0.2)
        main.picture("weather")
        main.click(CONTROLS, 15)
        opened("lux-command-center")
        main.click(WEATHER, 15)
        opened("lux-weather-pane")
        key("ESC")
        opened()
        for x, y in ((WEATHER, 15), (300, 500)):
            main.click(WEATHER, 15)
            opened("lux-weather-pane")
            main.click(x, y)
            opened()
        # With the keyboard: the link, then the button.
        before = len(started())
        main.click(WEATHER, 15)
        opened("lux-weather-pane")
        key("TAB", "TAB", "ENTER")
        opened()
        wait("the weather app", lambda: started()[before:] == ["weather-app "])

        def tell(**what):
            fakes["weather"].tell("emit", "/io/github/lexz451/Lux/Weather", "org.gtk.Actions", "Changed",
                                  "(@as [], @a{sb} {}, {'weather': <%s>}, @a{s(bgav)} {})" % weather_state(**what))
            time.sleep(0.3)

        desktop = f"{os.environ['XDG_DATA_HOME']}/applications/example.weather.desktop"
        os.rename(desktop, desktop + ".gone")
        time.sleep(0.5)
        tell(hours=0, days=0, source="not <markup")
        main.click(WEATHER, 15)
        opened("lux-weather-pane")
        time.sleep(0.2)
        main.picture("weather-little")
        key("TAB", "ENTER")
        time.sleep(0.3)
        expect(started()[before:], ["weather-app "], "programs started")
        os.rename(desktop + ".gone", desktop)
        # Nothing known any more, with the pane open.
        tell(now=False, hours=0, days=0)
        opened()
        main.go(700, 400)
        time.sleep(0.3)
        assert main.bar() == without, "weather without data is still in the bar"
        tell()
        assert main.bar() == there, "the weather didn't come back"
        ini("[panel]\nweather=false\n")
        assert main.bar() == without, "left out, but still in the bar"
        ini("")
        assert main.bar() == there, "back in the bar, but not there"
        main.click(WEATHER, 15)
        opened("lux-weather-pane")
        service.end(kill=True)
        opened()
    finally:
        if service.process.poll() is None:
            service.end(kill=True)


MPRIS = "org.mpris.MediaPlayer2"
PLAYER = f"{MPRIS}.Player"
MPRIS_PATH = "/org/mpris/MediaPlayer2"
MUSIC = 80


def cover():
    """A made-up one."""
    path = f"{WORK}/cover.ppm"
    side = 300
    near = lambda x, y: (x - 190) ** 2 + (y - 120) ** 2 < 60 ** 2
    with open(path, "wb") as file:
        file.write(b"P6 %d %d 255\n" % (side, side))
        file.write(b"".join(bytes((250, 200, 120) if near(x, y) else (40 + y // 3, 70, 150 - y // 4))
                            for y in range(side) for x in range(side)))
    return f"file://{path}"


def about(title="Paper Lanterns", artist="Northbound Choir", art=None, length=228):
    texts = {"xesam:title": f"<{json.dumps(title)}>", "xesam:artist": f"<[{json.dumps(artist)}]>",
             "xesam:album": "<'Slow Weather'>", "mpris:length": f"<int64 {length * 1000000}>",
             "mpris:trackid": "<objectpath '/track/1'>", "mpris:artUrl": f"<{json.dumps(art or cover())}>"}
    return "{" + ", ".join(f"'{key}': {text}" for key, text in texts.items()) + "}"


class Player(Fake):
    def __init__(self, key, status="Playing", identity="Example Player", deaf=(), **properties):
        self.name = key
        nothing = {name: [[], [], ""] for name in ("PlayPause", "Play", "Previous", "Next")}
        super().__init__(key, "session", {"name": f"{MPRIS}.{key}", "deaf": list(deaf), "objects": {MPRIS_PATH: {
            MPRIS: {"properties": {"Identity": json.dumps(identity), "DesktopEntry": "''"}},
            PLAYER: {"properties": {"PlaybackStatus": f"'{status}'", "Metadata": about(), "Volume": "0.5",
                                    "Position": "int64 87000000", **properties},
                     "methods": {**nothing, "SetPosition": [["o", "x"], [], ""], "Seek": [["x"], [], ""]}}}}})
        time.sleep(0.5)

    def set(self, **properties):
        for name, text in properties.items():
            self.tell(MPRIS_PATH, PLAYER, name, text)
        time.sleep(0.3)

    def called(self, *wanted):
        wait(f"{wanted} at {self.name}", lambda: self.calls() == list(wanted), seconds=3)


def without_music():
    """The bar with nothing playing."""
    main.go(700, 400)
    time.sleep(0.3)
    return main.bar()


def music():
    """One player: the item, its clicks and wheel, the pane, a long pause, and its end."""
    without = without_music()
    player = Player("one")
    try:
        assert main.bar() != without, "nothing in the bar"
        main.go(MUSIC, 15)
        main.click(MUSIC, 15)
        opened("lux-music-pane")
        time.sleep(0.3)
        main.picture("music")
        main.click(MUSIC, 15)
        opened()
        main.click(MUSIC, 15, "BTN_MIDDLE")
        player.called("PlayPause ()")
        opened()
        wheel(down=False)
        time.sleep(0.4)
        wheel(down=True, times=2)
        time.sleep(0.6)
        sets = [call.split(" ")[-1] for call in player.calls() if call.startswith("set Volume")]
        expect(sets[:1] + sets[-1:], ["0.55000000000000004", "0.45000000000000001"], "volumes")
        # The keyboard: pause has it first, then next, the slider and previous.
        before = len(player.calls())
        main.click(MUSIC, 15)
        opened("lux-music-pane")
        time.sleep(0.2)
        key("SPACE", "TAB", "ENTER", "TAB", "RIGHT")
        time.sleep(0.5)
        key("TAB", "ENTER")
        time.sleep(0.3)
        expect(player.calls()[before:], ["PlayPause ()", "Next ()", "SetPosition ('/track/1', 92000000)", "Previous ()"],
               "what the keys did")
        main.click(WEATHER, 400)
        opened()
        # Paused: dimmed, then gone, and in the command center.
        player.set(PlaybackStatus="'Paused'")
        assert main.bar() != without, "gone as soon as it's paused"
        main.click(CONTROLS, 15)
        opened("lux-command-center")
        main.picture("music-paused")
        key("ESC")
        opened()
        main.go(700, 400)
        wait("the long pause", lambda: main.bar() == without, seconds=PAUSED_FOR + 3)
        main.click(CONTROLS, 15)
        opened("lux-command-center")
        time.sleep(0.2)
        main.picture("music-card")
        key("ESC")
        opened()
        main.go(700, 400)
        player.set(PlaybackStatus="'Playing'")
        assert main.bar() != without, "playing again, but not in the bar"
        ini("[panel]\nmusic=false\n")
        assert main.bar() == without, "left out, but still in the bar"
        ini("")
        assert main.bar() != without, "back in the bar, but not there"
        player.set(PlaybackStatus="'Stopped'")
        assert main.bar() == without, "stopped, but still in the bar"
        player.set(PlaybackStatus="'Playing'")
        # It crashes with the pane open.
        main.click(MUSIC, 15)
        opened("lux-music-pane")
        player.end(kill=True)
        opened()
        main.go(700, 400)
        time.sleep(0.3)
        assert main.bar() == without, "closed, but still in the bar"
    finally:
        end(player)


def end(*players):
    for player in players:
        if player.process.poll() is None:
            player.process.send_signal(signal.SIGCONT)
            player.end(kill=True)
    time.sleep(0.3)


def players():
    """Several: the last one that plays shows, the others have a row."""
    without = without_music()
    first = Player("first", Metadata=about("How Lighthouses Work", "", "https://example.org/a.png"), identity="Browser")
    second = Player("second")
    third = Player("third", status="Paused", Metadata=about("Third"))
    try:
        main.click(MUSIC, 15, "BTN_MIDDLE")
        second.called("PlayPause ()")
        main.click(MUSIC, 15)
        opened("lux-music-pane")
        time.sleep(0.2)
        main.picture("music-several")
        # From pause over next to the first row's.
        key("TAB", "TAB", "ENTER")
        first.called("PlayPause ()")
        key("TAB", "ENTER")
        third.called("PlayPause ()")
        key("ESC")
        opened()
        end(second)
        main.click(MUSIC, 15, "BTN_MIDDLE")
        first.called("PlayPause ()", "PlayPause ()")
        end(first)
        main.click(MUSIC, 15, "BTN_MIDDLE")
        third.called("PlayPause ()", "PlayPause ()")
        end(third)
        assert without_music() == without, "all closed, but still in the bar"
    finally:
        end(first, second, third)


def odd_players():
    """Nonsense, one that hangs, a volume that does nothing, long and right-to-left titles."""
    without = without_music()
    odd = Player("odd", Metadata="'text'", Volume="'loud'", Position="'here'", CanPlay="5")
    try:
        assert main.bar() != without, "a player without a title has no name in the bar"
        for metadata in ("[1, 2]", "{1: <2>}", "{'xesam:title': <5>, 'xesam:artist': <7>, 'mpris:length': <'long'>}",
                         "{'mpris:length': <int64 -5>, 'mpris:trackid': <'not a path'>, 'mpris:artUrl': <'data:x'>}",
                         "@a{sv} {}"):
            odd.set(Metadata=metadata)
        main.click(MUSIC, 15)
        opened("lux-music-pane")
        time.sleep(0.2)
        main.picture("music-nothing-known")
        key("ESC")
        opened()
        main.go(MUSIC, 15)
        wheel(down=True)
        odd.process.send_signal(signal.SIGSTOP)
        main.click(MUSIC, 15)
        opened("lux-music-pane")
        other = Player("other", deaf=["Volume"])
        try:
            key("ESC")
            opened()
            main.click(MUSIC, 15, "BTN_MIDDLE")
            other.called("PlayPause ()")
            wheel(down=True)
            time.sleep(2.8)
            wheel(down=True)
            time.sleep(0.5)
            sets = [call for call in other.calls() if call.startswith("set")]
            expect(len(sets), 1, "times a volume was set that does nothing")
            for name, title, artist in (("long", "A Very Long Title That Goes On and On " * 9, "Someone " * 40),
                                        ("rtl", "שלום עולם", "Northbound Choir"),
                                        ("rtl-long", "אבגדהוזחטיכלמנסעפצקרשת " * 9, "فرقة الشمال")):
                other.set(Metadata=about(title, artist))
                main.click(MUSIC, 15)
                opened("lux-music-pane")
                time.sleep(0.2)
                main.picture(f"music-{name}")
                key("ESC")
                opened()
        finally:
            end(other)
    finally:
        end(odd)


AGENTS = 62


class Agents:
    """The real lux-agents, reading session files made here, each of a real process."""

    def __init__(self):
        self.folder = f"{WORK}/agents/sessions"
        shutil.rmtree(f"{WORK}/agents", ignore_errors=True)
        self.processes, self.files = [], {}
        # Its folder isn't there yet: it has to notice when it comes.
        self.program = subprocess.Popen([f"{args.shell}/lux-agents"],
                                        env={**os.environ, "LUX_AGENTS_FOLDERS": self.folder})
        time.sleep(0.6)

    def start(self, name, status="idle", project="lux", ago=0, command=("sleep", "600")):
        process = subprocess.Popen(command)
        self.processes.append(process)
        self.write(process.pid, name=name, status=status, cwd=f"/home/someone/{project}", ago=ago)
        return process

    def write(self, pid, ago=0, **values):
        with open(f"/proc/{pid}/stat") as file:
            started = file.read().rsplit(")", 1)[1].split()[19]
        known = self.files.setdefault(pid, {"pid": pid, "kind": "interactive", "procStart": started})
        known.update(values, statusUpdatedAt=int((time.time() - ago) * 1000))
        os.makedirs(self.folder, exist_ok=True)
        with open(f"{self.folder}/{pid}.json", "w") as file:
            json.dump(known, file)

    def end(self):
        for process in [*self.processes, self.program]:
            process.kill()
            process.wait(5)


def quiet_bar():
    """The bar once it stands still: the face blinks, and is happy for a while."""
    main.go(700, 400)
    time.sleep(1.4)
    return main.bar()


def agents():
    """The face for each state, the pane, going to a terminal, a crash, and odd files."""
    without = quiet_bar()
    agents = Agents()
    windows = []
    try:
        assert quiet_bar() == without, "a face without a session"
        first = agents.start("Fix the dock", ago=7300)
        resting = quiet_bar()
        assert resting != without, "a session, but no face"
        main.picture("agents-resting")
        agents.write(first.pid, status="busy", ago=250)
        second = agents.start("Read the release notes of Wayfire and say what changes for the plugins", "busy", "notes", ago=30)
        working = quiet_bar()
        assert working != resting, "working looks like resting"
        main.picture("agents-working")
        third = agents.start("Rename the settings pages", "waiting", "settings", ago=5)
        asking = quiet_bar()
        assert asking not in (working, resting), "one that needs the user isn't seen"
        main.picture("agents-asking")
        main.click(AGENTS, 15)
        opened("lux-agents-pane")
        time.sleep(0.3)
        main.picture("agents-pane")
        main.click(CONTROLS, 15)
        opened("lux-command-center")
        main.click(AGENTS, 15)
        opened("lux-agents-pane")
        key("ESC")
        opened()
        # Done after a while of work: happy, then as before.
        third.kill()
        third.wait(5)
        assert quiet_bar() == working, "one that crashed is still there"
        agents.write(first.pid, status="idle")
        happy = quiet_bar()
        assert happy != working, "nothing shows that one is done"
        main.picture("agents-happy")
        agents.write(second.pid, status="idle", ago=0)
        time.sleep(6)
        assert quiet_bar() == resting, "still happy"
        # What isn't as expected is left out and harms nothing.
        for name, text in (("1.json", "{"), ("2.json", "[]"), ("3.json", '{"pid": "x", "kind": "interactive"}'),
                           ("4.json", '{"pid": 1, "kind": "interactive", "status": "idle", "cwd": "/", "procStart": "0", "statusUpdatedAt": 1}')):
            with open(f"{agents.folder}/{name}", "w") as file:
                file.write(text)
        os.mkfifo(f"{agents.folder}/5.json")
        agents.write(second.pid, status="something new")
        assert quiet_bar() == resting, "odd files change the face"
        # Two windows; the row goes to the one the session runs in.
        for at in (1, 2):
            pid_file = f"{WORK}/agents/{at}"
            windows.append(subprocess.Popen(["foot", "-a", f"foot{at}", "sh", "-c", f"echo $$ > {pid_file}; sleep 600; true"],
                                            stderr=subprocess.DEVNULL))
            wait("a window", lambda: any(v["app-id"] == f"foot{at}" for v in ipc.call("window-rules/list-views")))
            wait("its shell", lambda: os.path.exists(pid_file) and os.path.getsize(pid_file) > 0)
        focused = lambda: next((v["app-id"] for v in ipc.call("window-rules/list-views") if v["activated"]), None)
        wait("the second window in front", lambda: focused() == "foot2")
        with open(f"{WORK}/agents/1") as file:
            agents.write(int(file.read()), name="In a terminal", status="waiting", cwd="/home/someone/lux")
        time.sleep(0.6)
        main.click(AGENTS, 15)
        opened("lux-agents-pane")
        time.sleep(0.3)
        main.click(AGENTS + 60, 70)
        opened()
        wait("the session's window", lambda: focused() == "foot1")
        ini("[panel]\nagents=false\n")
        for window in windows:
            window.kill()
            window.wait(5)
        assert quiet_bar() == without, "left out, but still in the bar"
        ini("")
        assert quiet_bar() != without, "back in the bar, but not there"
        # lux-agents crashes with the pane open.
        main.click(AGENTS, 15)
        opened("lux-agents-pane")
        agents.program.kill()
        agents.program.wait(5)
        opened()
        assert quiet_bar() == without, "a face without lux-agents"
    finally:
        for window in windows:
            window.kill()
            window.wait(5)
        agents.end()


ITEM = "org.kde.StatusNotifierItem"


def tray_icon(at):
    icons = ("mail-unread", "folder-remote", "audio-input-microphone", "network-vpn", "printer", "camera-photo")
    fake = Fake(f"tray{at}", "session", {"name": f"org.example.tray{at}", "objects": {"/StatusNotifierItem": {ITEM: {
        "properties": {"Menu": "objectpath '/Menu'", "Status": "'Active'", "Title": f"'Icon {at}'", "IconName": f"'{icons[at % 6]}-symbolic'"},
        "methods": {"Activate": [["i", "i"], [], ""]}}},
        "/Menu": {"com.canonical.dbusmenu": {"methods": {
            "GetLayout": [["i", "i", "as"], ["u", "(ia{sv}av)"],
                          "(uint32 1, (0, @a{sv} {}, [<(1, {'label': <'Something'>}, @av [])>]))"],
            "AboutToShow": [["i"], ["b"], "(false,)"], "Event": [["i", "s", "v", "u"], [], ""]}}}}})
    subprocess.run(["gdbus", "call", "--session", "-d", "org.kde.StatusNotifierWatcher", "-o", "/StatusNotifierWatcher",
                    "-m", "org.kde.StatusNotifierWatcher.RegisterStatusNotifierItem", f"org.example.tray{at}"],
                   check=True, stdout=subprocess.DEVNULL)
    return fake


def screens():
    """A second screen that is narrow: the title goes first, then tray icons; panes open there."""
    known = {o["name"] for o in ipc.call("window-rules/list-outputs")}
    ipc.call("wayfire/create-headless-output", width=700, height=600)
    wait("the second screen", lambda: len(ipc.call("window-rules/list-outputs")) == len(known) + 1)
    name = next(o["name"] for o in ipc.call("window-rules/list-outputs") if o["name"] not in known)
    second = Screen(name)
    time.sleep(1)
    icons, player = [], Player("one")
    try:
        main.picture("wide")
        second.picture("narrow-0")
        second.click(MUSIC, 15)
        opened("lux-music-pane")
        second.picture("narrow-pane")
        main.click(MUSIC, 15)
        opened("lux-music-pane")
        main.click(MUSIC, 15)
        opened()
        for at in range(12):
            icons.append(tray_icon(at))
        time.sleep(0.6)
        main.picture("wide-12")
        second.picture("narrow-12")
        # Seven to nine have room there, with the length of the date, and the arrow is before
        # them: the first thing from the left.
        pressed = []
        for x in range(132, 204, 4):
            second.click(x, 15)
            time.sleep(0.2)
            second.picture("narrow-folded")
            key("ENTER")
            time.sleep(0.4)
            pressed = [at for at, icon in enumerate(icons) if icon.calls()]
            if pressed:
                break
        expect(pressed in ([7], [8], [9]), True, f"one icon behind the arrow pressed, not {pressed}")
        # The menu of one there, which opens from the menu it's in.
        # It's centered below the arrow, which is 34 wide with x within 4 of its left edge. Each
        # icon there is 32 wide.
        middle = x + 15
        tenth = middle + 32 * (10 - (pressed[0] + 11) / 2)
        second.click(middle, 15)
        time.sleep(0.2)
        second.click(tenth, 58, "BTN_RIGHT")
        time.sleep(0.4)
        second.picture("narrow-menu")
        key("ENTER")
        time.sleep(0.3)
        clicked = [at for at, icon in enumerate(icons) if any(call.startswith("Event") for call in icon.calls())]
        expect(clicked, [10], "icons whose menu was used")
        # The keyboard is the apps' again: this Escape must reach none of ours.
        key("ESC")
        for icon in icons:
            icon.end(kill=True)
        time.sleep(0.5)
        second.picture("narrow-again")
        second.click(MUSIC, 15)
        opened("lux-music-pane")
        ipc.call("wayfire/destroy-headless-output", output=name)
        time.sleep(0.8)
        opened()
        main.click(MUSIC, 15)
        opened("lux-music-pane")
        key("ESC")
        opened()
    finally:
        for icon in icons:
            if icon.process.poll() is None:
                icon.end(kill=True)
        end(player)
        if name in {o["name"] for o in ipc.call("window-rules/list-outputs")}:
            ipc.call("wayfire/destroy-headless-output", output=name)
        time.sleep(0.5)


BLUEZ = "org.bluez"
PODS = "/com/superwhisper/Pods"
AIRPODS = "/org/bluez/hci0/dev_A"


def bluetooth(transport):
    """BlueZ with connected AirPods, a mouse and a keyboard that is off."""
    music = "0000110b-0000-1000-8000-00805f9b34fb"
    objects = {
        "/org/bluez/hci0": "'org.bluez.Adapter1': {'Powered': <true>}",
        AIRPODS: "'org.bluez.Device1': {'Paired': <true>, 'Connected': <true>, 'ServicesResolved': <true>, "
                 "'Alias': <'AirPods'>, 'Icon': <'audio-headphones'>, 'Modalias': <'bluetooth:v004Cp201BdB087'>, "
                 f"'UUIDs': <['{music}']>}}",
        "/org/bluez/hci0/dev_B": "'org.bluez.Device1': {'Paired': <true>, 'Connected': <true>, 'Alias': <'Mouse'>, "
                                 "'Icon': <'input-mouse'>}, 'org.bluez.Battery1': {'Percentage': <byte 0x32>}",
        "/org/bluez/hci0/dev_C": "'org.bluez.Device1': {'Paired': <true>, 'Connected': <false>, "
                                 "'Alias': <'Keyboard'>, 'Icon': <'input-keyboard'>}",
    }
    if transport:
        objects[f"{AIRPODS}/fd0"] = "'org.bluez.MediaTransport1': {'State': <'active'>}"
    answer = ", ".join(f"objectpath '{path}': {{{interfaces}}}" for path, interfaces in objects.items())
    return Fake("bluez", "system", {"name": BLUEZ, "objects": {
        "/": {"org.freedesktop.DBus.ObjectManager": {"methods": {
            "GetManagedObjects": [[], ["a{oa{sa{sv}}}"], f"({{{answer}}},)"]}}},
        AIRPODS: {"org.bluez.Device1": {"properties": {"ServicesResolved": "true"},
                                        "methods": {"ConnectProfile": [["s"], [], None]}}}}})


def pods():
    return Fake("pods", "session", {"name": "com.superwhisper.Pods", "objects": {PODS: {"com.superwhisper.Pods1": {
        "properties": {
            "Connected": "true", "NoiseMode": "'off'", "Capabilities": "['adaptive', 'noise_control', 'noise_off']",
            "Batteries": "{'left': (true, false, byte 0x53), 'right': (true, false, byte 0x52), "
                         "'case': (true, true, byte 0x3d), 'headset': (false, false, byte 0x00)}"},
        "methods": {"SetNoiseMode": [["s"], ["s"], "('sent',)"]}}}}})


def airpods():
    """Their battery and noise control in the Bluetooth list; without Pods, a list as before."""
    fake = bluetooth(transport=True)
    try:
        for there in (True, False):
            helper = pods() if there else None
            main.click(CONTROLS, 15)
            opened("lux-command-center")
            time.sleep(0.3)
            main.click(*BLUETOOTH_ARROW)
            time.sleep(0.6)
            main.picture("airpods" if there else "airpods-without-pods")
            if helper:
                main.click(*CANCEL_NOISE)
                wait("the mode", lambda: "SetNoiseMode ('anc',)" in helper.calls())
                # Changed on the AirPods themselves.
                helper.tell(PODS, "com.superwhisper.Pods1", "NoiseMode", "'transparency'")
                time.sleep(0.3)
                main.picture("airpods-transparency")
                helper.end()
            key("ESC")
            opened()
    finally:
        fake.end()


def airpods_calls_only():
    """lux-bridge asks for the connection for music where it's missing, once, and only there."""
    for missing in (True, False):
        fake = bluetooth(transport=not missing)
        with open(f"{WORK}/bridge.log", "w") as log:
            bridge = subprocess.Popen([f"{args.shell}/lux-bridge"], stdout=log, stderr=log,
                                      env={**os.environ, "LUX_SESSION": "1"})
        try:
            time.sleep(2)
            for _ in range(2):
                fake.tell(AIRPODS, "org.bluez.Device1", "ServicesResolved", "true")
                fake.tell("emit", "/", "org.freedesktop.DBus.ObjectManager", "InterfacesRemoved",
                          f"(objectpath '{AIRPODS}/fd0', ['org.bluez.MediaTransport1'])")
                time.sleep(9.5)
            asked = [call for call in fake.calls() if call.startswith("ConnectProfile")]
            expect(len(asked), 1 if missing else 0, "times asked")
        finally:
            bridge.kill()
            bridge.wait(5)
            fake.end()


CASES = [controls_open, airpods, airpods_calls_only, menu, corners, day_weather, wired, weather, agents, music, players, odd_players, screens, menu_without_logind]


def main_loop():
    chosen = [case for case in CASES if not args.cases or case.__name__ in args.cases]
    stand_ins()
    look()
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
