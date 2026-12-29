"""Cmd+Tab (compositor/plugins/lux-switcher): what it shows and where it goes, and what may
come at the wrong moment: windows that close, open or change size, a screen that is unplugged
or locked, another program's grab. After each case no app may be left with a key down. Says
whether Wayfire is still there. At scales 2 and 1.

usage: dev/bench.sh --run python3 dev/bench/switcher.py [--shell DIR] [--shots DIR] [--scale 1|2] [CASE...]
       dev/bench.sh --run python3 dev/bench/switcher.py --time | --time-old

--shell also starts the dock from there, for names and icons. --time measures how long after
the key the screen changes, and what the cards cost; --time-old the same of Wayfire's own
switcher, which it puts in place of this one. Nothing else should be busy then.
"""

import argparse
import json
import os
import socket
import statistics
import struct
import subprocess
import sys
import time

parser = argparse.ArgumentParser()
parser.add_argument("--shell")
parser.add_argument("--shots")
parser.add_argument("--time", action="store_true")
parser.add_argument("--time-old", action="store_true")
parser.add_argument("--scale", choices=("1", "2"))
parser.add_argument("cases", nargs="*")
# keys.py takes the helpers from here.
args = parser.parse_args(None if __name__ == "__main__" else [])

SECOND_SCREEN = "HEADLESS-2"
STILL = "sleep 600"
BUSY = "i=0; while :; do i=$((i+1)); echo $i; sleep 0.03; done"


class Ipc:
    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(5)
        self.socket.connect(os.environ["WAYFIRE_SOCKET"])

    def read(self, size):
        data = b""
        while len(data) < size:
            part = self.socket.recv(size - len(data))
            if not part:
                raise EOFError
            data += part
        return data

    def ask(self, method, **data):
        message = json.dumps({"method": method, "data": data}).encode()
        self.socket.sendall(struct.pack("<I", len(message)) + message)
        return json.loads(self.read(struct.unpack("<I", self.read(4))[0]))

    def call(self, method, **data):
        reply = self.ask(method, **data)
        if isinstance(reply, dict) and "error" in reply:
            raise AssertionError(f"{method}: {reply['error']}")
        return reply


ipc = Ipc()
programs = {}
# What stands for Cmd: other keyboards than Apple's have it at Alt.
CMD = "KEY_LEFTALT"


def wait(what, ready, seconds=5):
    end = time.monotonic() + seconds
    while not ready():
        if time.monotonic() > end:
            raise AssertionError(f"waited too long for {what}")
        time.sleep(0.01)


def views():
    return [v for v in ipc.call("window-rules/list-views") if v["mapped"] and v["role"] == "toplevel"]


def find(name):
    """By the title, which open_window sets."""
    return next((v for v in views() if v["title"] == name), None)


def focused():
    info = ipc.call("window-rules/get-focused-view")["info"]
    return info and info["title"]


def build(name, *protocols, libraries=("-lwayland-client",)):
    """The program of this name beside this script, once."""
    folder = os.environ["XDG_CACHE_HOME"]
    program = f"{folder}/{name}"
    if os.path.exists(program):
        return program
    sources = [os.path.join(os.path.dirname(os.path.abspath(__file__)), f"{name}.c")]
    for protocol in protocols:
        path = f"{folder}/{os.path.basename(protocol)}"
        for kind, end in (("client-header", "h"), ("private-code", "c")):
            subprocess.run(["wayland-scanner", kind, f"/usr/share/wayland-protocols/{protocol}.xml", f"{path}.{end}"],
                           check=True)
        sources.append(f"{path}.c")
    subprocess.run(["cc", "-I", folder, *sources, "-o", program, *libraries], check=True)
    return program


def told(name):
    """What the window's program was told, line by line. Not for a terminal."""
    path = f"{os.environ['XDG_CACHE_HOME']}/{name}.told"
    if not os.path.exists(path):
        return []
    with open(path) as file:
        return file.read().splitlines()


def open_log(name):
    """What `told` reads. Appended to, so that it can be emptied meanwhile."""
    path = f"{os.environ['XDG_CACHE_HOME']}/{name}.told"
    open(path, "w").close()
    return open(path, "a")


def keys_down(name):
    """What its program takes for held."""
    down, modifiers = set(), "0"
    for line in told(name):
        what, *rest = line.split()
        if what in ("enter", "leave"):
            down, modifiers = set(rest), "0"
        elif what == "down":
            down.add(rest[0])
        elif what == "up":
            down.discard(rest[0])
        elif what == "modifiers":
            modifiers = rest[0]
    return down | ({f"modifiers {modifiers}"} if modifiers != "0" else set())


def open_window(name, app="foot", x=100, y=100, width=600, height=400, script=None, drags=False):
    """With a script it's a terminal, which has a title bar."""
    if script:
        programs[name] = subprocess.Popen(
            ["foot", "--app-id", app, "--title", name, "-o", "locked-title=yes", "-o", "csd.preferred=server",
             "sh", "-c", script], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    else:
        with open_log(name) as file:
            programs[name] = subprocess.Popen(
                [build("client", "stable/xdg-shell/xdg-shell"), name, app, *(["drag"] if drags else [])], stdout=file)
    wait(f"the window {name}", lambda: find(name))
    ipc.call("window-rules/configure-view", id=find(name)["id"],
             geometry={"x": x, "y": y, "width": width, "height": height})
    wait(f"the focus on {name}", lambda: focused() == name)


def close_window(name):
    process = programs.pop(name)
    process.kill()
    process.wait()
    wait(f"{name} to close", lambda: not find(name))


def key(name, down):
    ipc.call("stipc/feed_key", key=name, state=down)


def tap(name):
    key(name, True)
    key(name, False)


def state():
    return ipc.call("lux-switcher/state")


def names():
    return [next(v["title"] for v in views() if v["id"] == card["window"]) for card in state()["cards"]]


def selected():
    now = state()
    return names()[now["selected"]] if now["open"] else None


def open_cards(presses=1):
    key(CMD, True)
    for _ in range(presses):
        tap("KEY_TAB")
    wait("the cards", lambda: state()["shown"], 1)


def let_go():
    key(CMD, False)
    assert not state()["open"], "still open after letting go"


def goes_to(name):
    wait(f"{name} in front, not {focused()}", lambda: focused() == name, 2)


def expect(got, wanted, what):
    assert got == wanted, f"{what}: {got}, not {wanted}"


def shot(name):
    if args.shots:
        os.makedirs(args.shots, exist_ok=True)
        subprocess.run(["grim", "-o", "HEADLESS-1", f"{args.shots}/{name}-{SCALE}.png"], check=True)


def plugins(change):
    now = ipc.call("wayfire/get-config-option", option="core/plugins")["value"]
    ipc.call("wayfire/set-config-options", **{"core/plugins": change(now)})
    return now


def buffers():
    """How many descriptors of pictures on the graphics card Wayfire has."""
    credentials = ipc.socket.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("3i"))
    folder = f"/proc/{struct.unpack('3i', credentials)[0]}/fd"
    count = 0
    for name in os.listdir(folder):
        try:
            count += "dmabuf" in os.readlink(f"{folder}/{name}")
        except FileNotFoundError:
            pass
    return count


def three():
    for i, name in enumerate(("one", "two", "three")):
        open_window(name, name, 100 + 150 * i, 100 + 80 * i)


# ------------------------------------------------------------------------ the cases


def quick():
    """A short press goes to the last one, and no cards show."""
    three()
    for wanted in ("two", "three", "two"):
        key(CMD, True)
        tap("KEY_TAB")
        now = state()
        assert now["open"] and not now["shown"], "the cards show at once"
        expect(focused(), {"two": "three", "three": "two"}[wanted], "the focus while it's held")
        let_go()
        goes_to(wanted)


def keys():
    three()
    open_cards()
    expect(names(), ["three", "two", "one"], "the last used first")
    expect(selected(), "two", "the first press")
    tap("KEY_TAB")
    expect(selected(), "one", "the second")
    tap("KEY_TAB")
    expect(selected(), "three", "around")
    key("KEY_LEFTSHIFT", True)
    tap("KEY_TAB")
    key("KEY_LEFTSHIFT", False)
    expect(selected(), "one", "back, and letting go of Shift doesn't choose")
    tap("KEY_LEFT")
    expect(selected(), "two", "the left arrow")
    tap("KEY_RIGHT")
    expect(selected(), "one", "the right arrow")
    tap("KEY_UP")
    expect(selected(), "one", "up in the only row")
    shot("three")
    let_go()
    goes_to("one")
    # Escape and Enter while it's still held.
    open_cards()
    tap("KEY_ESC")
    wait("Escape", lambda: not state()["open"], 1)
    expect(focused(), "one", "after Escape")
    key(CMD, False)
    expect(focused(), "one", "after Escape and letting go")
    open_cards()
    tap("KEY_ENTER")
    wait("Enter", lambda: not state()["open"], 1)
    key(CMD, False)
    goes_to("three")
    # The other way first.
    key(CMD, True)
    key("KEY_LEFTSHIFT", True)
    tap("KEY_TAB")
    key("KEY_LEFTSHIFT", False)
    expect(selected(), "two", "Shift first")
    let_go()
    goes_to("two")


def mouse():
    three()
    ipc.call("stipc/move_cursor", x=720, y=450)
    open_cards(2)
    expect(selected(), "one", "a pointer that rests on a card")
    card = state()["cards"][1]
    ipc.call("stipc/move_cursor", x=card["x"], y=card["y"] + 5)
    expect(selected(), "two", "the pointer on a card")
    ipc.call("stipc/feed_button", combo="BTN_LEFT", mode="full")
    wait("the click", lambda: not state()["open"], 1)
    key(CMD, False)
    goes_to("two")
    open_cards()
    ipc.call("stipc/move_cursor", x=20, y=700)
    ipc.call("stipc/feed_button", combo="BTN_LEFT", mode="full")
    wait("the click outside", lambda: not state()["open"], 1)
    key(CMD, False)
    expect(focused(), "two", "after a click outside")


def apps():
    """One card for each app, or for each window without the shortcuts of a Mac."""
    three()
    open_window("two b", "two", 300, 300)
    open_cards()
    expect(names(), ["two b", "three", "one"], "one for each app")
    expect([c["windows"] for c in state()["cards"]], [2, 1, 1], "windows")
    let_go()
    goes_to("three")
    ipc.call("wayfire/set-config-options", **{"lux-switcher/apps": "false"})
    open_cards()
    expect(names(), ["three", "two b", "two", "one"], "one for each window")
    let_go()
    goes_to("two b")
    ipc.call("wayfire/set-config-options", **{"lux-switcher/apps": "true"})
    # Again only two windows of one app.
    close_window("one")
    close_window("three")
    open_cards()
    expect(names(), ["two b"], "one app")
    let_go()
    expect(focused(), "two b", "the only app")


def minimized():
    three()
    ipc.call("wm-actions/set-minimized", view_id=find("two")["id"], state=True)
    open_cards()
    assert "two" in names(), "a minimized one is there"
    while selected() != "two":
        tap("KEY_TAB")
    time.sleep(0.1)
    shot("minimized")
    let_go()
    goes_to("two")
    expect(find("two")["minimized"], False, "minimized")
    # All of them: nothing has the focus, and a short press brings back the last.
    for name in ("one", "three", "two"):
        ipc.call("wm-actions/set-minimized", view_id=find(name)["id"], state=True)
    time.sleep(0.4)
    key(CMD, True)
    tap("KEY_TAB")
    wanted = selected()
    let_go()
    goes_to(wanted)


def workspaces():
    three()
    screen = ipc.call("window-rules/list-outputs")[0]
    ipc.call("vswitch/set-workspace", x=1, y=0, **{"output-id": screen["id"]})
    time.sleep(0.6)
    open_window("four", "four")
    key(CMD, True)
    tap("KEY_TAB")
    let_go()
    goes_to("three")
    # At once back, while the workspace still slides in.
    key(CMD, True)
    tap("KEY_TAB")
    let_go()
    goes_to("four")
    key(CMD, True)
    tap("KEY_TAB")
    let_go()
    goes_to("three")
    wait("the first workspace", lambda: ipc.call("window-rules/list-outputs")[0]["workspace"]["x"] == 0, 2)
    # Many times, at any moment of that. Once it went nowhere in about a hundred.
    for i in range(60):
        before = focused()
        key(CMD, True)
        tap("KEY_TAB")
        let_go()
        time.sleep(0.001 * (i * 37 % 350))
        expect(focused(), "four" if before == "three" else "three", f"press {i}")
    # From a workspace without windows, back to the last one.
    time.sleep(0.6)
    last = focused()
    ipc.call("vswitch/set-workspace", x=1, y=1, **{"output-id": screen["id"]})
    time.sleep(0.6)
    key(CMD, True)
    tap("KEY_TAB")
    let_go()
    goes_to(last)


def closing():
    """Windows that close, open and change size while it's open, and the last one."""
    three()
    open_window("four", "four")
    open_cards()
    expect(selected(), "three", "the first press")
    close_window("four")
    expect(selected(), "three", "one before it closed")
    close_window("three")
    expect(names(), ["two", "one"], "the selected one closed")
    assert selected() in ("one", "two")
    open_programs = subprocess.Popen(["foot", "--app-id", "five", "--title", "five", "sh", "-c", STILL],
                                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    programs["five"] = open_programs
    wait("the new one", lambda: "five" in names())
    expect(names()[-1], "five", "the new one's place")
    for size in (1, 200, 900, 300, 3000, 1200):
        ipc.call("window-rules/configure-view", id=find("one")["id"],
                 geometry={"x": 50, "y": 50, "width": size, "height": size // 2 + 1})
        time.sleep(0.05)
    time.sleep(1.2)
    for name in ("five", "two", "one"):
        close_window(name)
    expect(state()["open"], False, "open without a window")
    key(CMD, False)
    # Before the cards show, too.
    three()
    key(CMD, True)
    tap("KEY_TAB")
    for name in ("three", "two", "one"):
        close_window(name)
    let_go()


def pixel(x, y):
    picture = subprocess.run(["grim", "-s", "1", "-t", "ppm", "-g", f"{x},{y} 1x1", "-"],
                             check=True, capture_output=True).stdout
    return tuple(picture[-3:])


def coming_and_going():
    """The last card still gets new pictures when windows come and go all the time."""
    path = f"{os.environ['XDG_CACHE_HOME']}/green"
    # Again and again: a change of its size takes the color away.
    paint = r"printf '\033[?25l\033[48;2;%sm\033[2J'"
    open_window("last", "last", script=f"color='200;0;0'; while :; do [ -e {path} ] && color='0;200;0'; "
                                       f"{paint} $color; sleep 0.05; done")
    for i in range(11):
        open_window(f"window {i}", f"app {i}", 30 * i, 20 * i)
    open_cards()
    card = state()["cards"][-1]
    expect(names()[-1], "last", "the last card")
    # Above the middle there is the picture, whatever the windows do to the card's place.
    at = int(card["x"]), int(card["y"] - 10)

    def red():
        now = pixel(*at)
        return now[0] > 150 and now[1] < 50

    wait("the last card to be red", red)
    open(path, "w").close()
    for i in range(10):
        if i % 2:
            close_window("guest")
        else:
            with open_log("guest") as file:
                programs["guest"] = subprocess.Popen(
                    [build("client", "stable/xdg-shell/xdg-shell"), "guest", "guest"], stdout=file)
            wait("the guest", lambda: "guest" in names())
        time.sleep(0.3)
    assert "guest" not in names()
    now = pixel(*at)
    let_go()
    os.remove(path)
    assert now[1] > 150 and now[0] < 50, f"the last card still has its old picture: {now}"


def left_behind():
    """No picture stays when windows close under their cards."""
    def at_rest():
        # What closed windows and the dock had goes with the first frames after a pause.
        time.sleep(1)
        open_window("last", "last")
        close_window("last")
        time.sleep(1)
        return buffers()

    before = at_rest()
    for _ in range(4):
        for i in range(6):
            open_window(f"window {i}", f"app {i}")
        open_cards()
        for name in names()[:5]:
            close_window(name)
        let_go()
        close_window(next(iter(programs)))
    # 20 pictures of three descriptors each.
    after = at_rest()
    assert after - before < 15, f"descriptors before and after: {before}, {after}"
    return f"fine ({before} descriptors before, {after} after)"


def no_app_id():
    """One card for each window without an app ID, by its title."""
    open_window("one", "")
    open_window("two", "")
    time.sleep(0.3)
    open_cards()
    expect([(card["name"], card["windows"]) for card in state()["cards"]], [("two", 1), ("one", 1)], "cards")
    let_go()
    goes_to("one")


def told_again():
    """The dock's names, after the plugin was away and an app came meanwhile."""
    if not args.shell:
        return "not tried without --shell"

    def shown_names():
        open_cards()
        found = [card["name"] for card in state()["cards"]]
        let_go()
        return found

    open_window("one", "org.gnome.TextEditor")
    time.sleep(0.5)
    expect(shown_names(), ["Text Editor"], "names")
    before = plugins(lambda now: now.replace("lux-switcher", ""))
    wait("the plugin to go", lambda: "error" in ipc.ask("lux-switcher/state"))
    open_window("two", "came.meanwhile")
    time.sleep(0.5)
    plugins(lambda _: before)
    wait("the plugin", lambda: "error" not in ipc.ask("lux-switcher/state"))
    open_window("three", "three")
    time.sleep(0.5)
    expect(shown_names(), ["three", "came.meanwhile", "Text Editor"], "names after it was away")


def nothing():
    """No windows at all."""
    key(CMD, True)
    tap("KEY_TAB")
    expect(state()["open"], False, "open without windows")
    key(CMD, False)


def fullscreen():
    three()
    ipc.call("wm-actions/set-fullscreen", view_id=find("three")["id"], state=True)
    time.sleep(0.4)
    open_cards()
    time.sleep(0.1)
    shot("fullscreen")
    let_go()
    goes_to("two")


def other_grab():
    """The key comes while a window is dragged, or is let go in the overview."""
    three()
    close_window("three")
    open_window("three", "three", 400, 260, script=STILL)
    # It isn't dragged while it still opens.
    time.sleep(0.5)
    box = find("three")["geometry"]
    ipc.call("stipc/move_cursor", x=box["x"] + 200, y=box["y"] + 15)
    ipc.call("stipc/feed_button", combo="BTN_LEFT", mode="press")
    for step in range(1, 9):
        ipc.call("stipc/move_cursor", x=box["x"] + 200 + 8 * step, y=box["y"] + 15 + 6 * step)
        time.sleep(0.012)
    key(CMD, True)
    tap("KEY_TAB")
    expect(state()["open"], False, "open during a drag")
    key(CMD, False)
    ipc.call("stipc/feed_button", combo="BTN_LEFT", mode="release")
    time.sleep(0.3)
    assert find("three")["geometry"] != box, "the window wasn't dragged"
    open_cards()
    ipc.call("expo/toggle")
    time.sleep(0.3)
    key(CMD, False)
    time.sleep(0.3)
    expect(state()["open"], False, "open after letting go")
    ipc.ask("expo/toggle")
    time.sleep(0.5)
    if ipc.call("window-rules/list-outputs")[0]["workspace"]["x"] != 0:
        raise AssertionError("another workspace")
    tap("KEY_ESC")
    time.sleep(0.3)


def dragging():
    """Something is dragged from an app: it isn't dropped by the cards."""
    open_window("target", "target", 50, 50)
    open_window("source", "source", 750, 50, drags=True)
    time.sleep(0.5)
    for held in (False, True):
        ipc.call("stipc/move_cursor", x=800, y=200)
        ipc.call("stipc/feed_button", combo="BTN_LEFT", mode="press")
        wait("the drag", lambda: told("source").count("drags") == held + 1, 1)
        for step in range(6):
            ipc.call("stipc/move_cursor", x=800 + 10 * step, y=220)
            time.sleep(0.01)
        key(CMD, True)
        tap("KEY_TAB")
        if held:
            time.sleep(0.3)
            tap("KEY_TAB")
            tap("KEY_TAB")
            time.sleep(0.1)
            now, dropped = state()["shown"], told("source").count("let go")
            expect((now, dropped), (False, 1), "cards, and drops with the button still down")
        let_go()
        goes_to("target")
        ipc.call("stipc/move_cursor", x=200, y=200)
        time.sleep(0.05)
        ipc.call("stipc/feed_button", combo="BTN_LEFT", mode="release")
        wait("the drop", lambda: told("target").count("got it") == held + 1, 1)
        expect(told("source").count("got it"), 0, "dropped where it came from")
        # Back, for the next.
        ipc.call("window-rules/focus-view", id=find("source")["id"])
        goes_to("source")


def screens():
    """Unplugged while it's open; windows of another screen."""
    three()
    ipc.call("wayfire/create-headless-output", width=1280, height=720)
    wait("the second screen", lambda: len(ipc.call("window-rules/list-outputs")) == 2)
    second = next(o for o in ipc.call("window-rules/list-outputs") if o["name"] != "HEADLESS-1")
    ipc.call("window-rules/configure-view", id=find("one")["id"], output_id=second["id"])
    time.sleep(0.3)
    open_cards(2)
    expect(selected(), "one", "the other screen's")
    let_go()
    goes_to("one")
    # A click on a window of the other screen, with the cards on this one.
    ipc.call("window-rules/focus-view", id=find("three")["id"])
    goes_to("three")
    open_cards()
    expect(state()["output"], "HEADLESS-1", "the screen it's on")
    there, window = second["geometry"], find("one")["geometry"]
    ipc.call("stipc/move_cursor", x=there["x"] + window["x"] + 50, y=there["y"] + window["y"] + 50)
    ipc.call("stipc/feed_button", combo="BTN_LEFT", mode="full")
    time.sleep(0.1)
    expect((state()["open"], focused()), (False, "one"), "open, and the focus, after a click there")
    key(CMD, False)
    time.sleep(0.1)
    expect(focused(), "one", "the focus after letting go")
    wait("the other screen", lambda: ipc.call("window-rules/get-focused-output")["info"]["name"] == second["name"], 2)
    open_cards()
    expect(state()["output"], second["name"], "the screen it's on")
    ipc.call("wayfire/destroy-headless-output", output=second["name"])
    wait("the screen to go", lambda: len(ipc.call("window-rules/list-outputs")) == 1)
    expect(state()["open"], False, "open on a screen that's gone")
    key(CMD, False)
    time.sleep(0.3)
    key(CMD, True)
    tap("KEY_TAB")
    let_go()


def see_through():
    """As the switch says at each opening. (Setting an option lets go of all keys.)"""
    three()
    for on in (True, False, True):
        ipc.call("wayfire/set-config-options", **{"lux-switcher/see_through": str(on).lower()})
        open_cards()
        expect(state()["glass"], on, "glass")
        time.sleep(0.3)
        if on:
            shot("see-through")
        tap("KEY_TAB")
        time.sleep(1.2)
        if not on:
            close_window("two")
            expect(state()["glass"], False, "glass")
        let_go()
    open_cards()
    close_window("one")
    expect(state()["glass"], True, "glass after a window closed")
    let_go()
    ipc.call("wayfire/set-config-options", **{"lux-switcher/see_through": "false"})


def lock_screen():
    """A locker that has locked."""
    locker = subprocess.Popen([build("locker", "staging/ext-session-lock/ext-session-lock-v1")],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    expect(locker.stdout.readline(), b"locked\n", "the locker")
    return locker


def unlock(locker):
    locker.stdin.write(b"unlock\n")
    locker.stdin.close()
    locker.wait(5)
    time.sleep(0.5)


def pixels():
    picture = subprocess.run(["grim", "-o", "HEADLESS-1", "-t", "ppm", "-"], check=True, capture_output=True).stdout
    return picture.split(b"\n", 3)[3]


def lock():
    """Nothing of it over the lock screen, and the keys do nothing there."""
    three()
    open_cards()
    locker = lock_screen()
    time.sleep(0.4)
    expect(state()["open"], False, "open over the lock screen")
    expect(set(pixels()), {0}, "colors on the lock screen")
    key(CMD, False)
    key(CMD, True)
    tap("KEY_TAB")
    expect(state()["open"], False, "opened on the lock screen")
    time.sleep(0.4)
    expect(set(pixels()), {0}, "colors on the lock screen")
    key(CMD, False)
    unlock(locker)
    expect(focused(), "three", "after unlocking")
    key(CMD, True)
    tap("KEY_TAB")
    let_go()
    goes_to("two")


def lock_early():
    """Locked before the cards show, and a locker that crashes: still locked then."""
    three()
    build("locker", "staging/ext-session-lock/ext-session-lock-v1")
    ipc.call("wayfire/set-config-options", **{"lux-switcher/delay": 600})
    key(CMD, True)
    tap("KEY_TAB")
    locker = lock_screen()
    expect(state()["open"], False, "open once it's locked")
    time.sleep(0.7)
    expect(set(pixels()), {0}, "colors on the lock screen")
    key(CMD, False)
    ipc.call("wayfire/set-config-options", **{"lux-switcher/delay": 150})
    locker.kill()
    locker.wait()
    time.sleep(0.3)
    before, lines = pixels(), [told(name) for name in programs]
    for name in ("KEY_TAB", "KEY_ENTER", "KEY_ESC"):
        key(CMD, True)
        tap("KEY_TAB")
        expect(state()["open"], False, "opened without the locker")
        time.sleep(0.2)
        tap(name)
        key(CMD, False)
    assert pixels() == before, "the screen changed without the locker"
    expect([told(name) for name in programs], lines, "what apps were told while it was locked")
    unlock(lock_screen())
    expect(focused(), "three", "after unlocking")


def many():
    """All at once, in a hurry."""
    for i in range(12):
        open_window(f"window {i}", f"app {i}", 30 * i, 20 * i, 900, 600, script=BUSY if i % 4 == 0 else None)
    open_cards()
    expect(len(state()["cards"]), 12, "cards")
    if SCALE == "2":
        # At scale 1 they all fit in one row.
        before = state()["selected"]
        tap("KEY_DOWN")
        assert state()["selected"] > before, "a row down"
    time.sleep(0.2)
    shot("twelve")
    let_go()
    for i in range(40):
        key(CMD, True)
        for _ in range(i % 5 + 1):
            tap("KEY_TAB")
        time.sleep(0.05 * (i % 5))
        if i % 9 == 8:
            name = next(iter(programs))
            programs.pop(name).kill()
        let_go()


CASES = [quick, keys, mouse, apps, minimized, workspaces, closing, coming_and_going, left_behind, no_app_id, told_again, nothing,
         fullscreen, other_grab, dragging, screens, see_through, lock, lock_early, many]


# ----------------------------------------------------------------------- how fast


def timed(press):
    """Milliseconds from the last key to the first frame that differs, and to the last."""
    first, last = [], []
    for _ in range(5):
        press()
        time.sleep(0.7)
        reply = ipc.call("bench/key")
        first.append(reply["first"])
        last.append(reply["last"])
        key("KEY_TAB", False)
        key(CMD, False)
        time.sleep(0.6 if args.time_old else 0.2)
    if min(first) < 0:
        return "nothing changed"
    if press is not short and not args.time_old:
        # The cards' pictures go on being taken again.
        return f"first change {statistics.median(first):.1f} ({min(first):.1f}-{max(first):.1f})"
    return (f"first change {statistics.median(first):.1f} ({min(first):.1f}-{max(first):.1f}), "
            f"last {statistics.median(last):.1f} ({min(last):.1f}-{max(last):.1f})")


def short():
    key(CMD, True)
    tap("KEY_TAB")
    time.sleep(0.06)
    key(CMD, False)


def hold():
    key(CMD, True)
    key("KEY_TAB", True)


def second():
    key(CMD, True)
    tap("KEY_TAB")
    time.sleep(0.03)
    key("KEY_TAB", True)


def measure():
    if args.time_old:
        plugins(lambda now: now.replace("lux-switcher", "switcher"))
        wait("the other switcher", lambda: "error" in ipc.ask("lux-switcher/state"))
    print("milliseconds from the key; median (lowest-highest)")
    for i in range(12):
        open_window(f"window {i}", f"app {i}", 30 * i, 20 * i, 1000, 700, STILL)
        if i not in (2, 11):
            continue
        time.sleep(0.5)
        for see in ("",) if args.time_old else ("false", "true"):
            look = {"": "Wayfire's switcher", "false": "solid", "true": "see-through"}[see]
            print(f"{i + 1} windows, {look}")
            if see:
                ipc.call("wayfire/set-config-options", **{"lux-switcher/see_through": see})
            print("  short press, from letting go:", timed(short))
            print("  held, from the press:        ", timed(hold))
            print("  second press, from that:     ", timed(second), flush=True)
            if args.time_old:
                continue
            open_cards()
            ipc.call("bench/read")
            for _ in range(60):
                tap("KEY_TAB")
                time.sleep(0.016)
            print("  from card to card:", frames())
            time.sleep(0.2)
            ipc.call("bench/read")
            time.sleep(3.2)
            print("  held still:", frames(), flush=True)
            let_go()
            time.sleep(0.3)


def frames():
    read = ipc.call("bench/read")
    return (f"{read['frames']} frames, {read['gpu']:.2f} ms GPU, {read['cpu']:.2f} ms CPU, "
            f"{read['megapixels']:.2f} Mpx each")


# --------------------------------------------------------------------------- running


def nothing_held():
    for name in programs:
        wait(f"{name} to be told that all keys are up, not {keys_down(name)}", lambda: not keys_down(name), 1)


def clean_up():
    key(CMD, False)
    for process in programs.values():
        process.kill()
        process.wait()
    programs.clear()
    wait("the windows to close", lambda: not views())


def main():
    global SCALE
    dock = None
    if args.shell:
        dock = subprocess.Popen([os.path.join(args.shell, "lux-dock")], stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL)
        time.sleep(2)
    try:
        if args.time or args.time_old:
            measure()
            clean_up()
            return
        failed = 0
        for SCALE in [args.scale] if args.scale else ("2", "1"):
            # lux-displays sets it, by its own file.
            folder = os.path.join(os.environ["XDG_CONFIG_HOME"], "lux")
            os.makedirs(folder, exist_ok=True)
            with open(os.path.join(folder, "displays.ini"), "w") as file:
                file.write(f"[HEADLESS-1]\nscale = {SCALE}\n")
            ipc.call("lux-displays/reload")
            time.sleep(0.3)
            for case in CASES:
                if args.cases and case.__name__ not in args.cases:
                    continue
                try:
                    skipped = case()
                    nothing_held()
                    print(f"scale {SCALE}: {case.__name__}: {skipped or 'fine'}", flush=True)
                except AssertionError as error:
                    failed += 1
                    print(f"scale {SCALE}: {case.__name__}: FAILED: {error}", flush=True)
                clean_up()
        if failed:
            sys.exit(f"switcher: {failed} failed")
        print("switcher: all fine, and Wayfire is still there")
    except (EOFError, OSError) as error:
        sys.exit(f"switcher: Wayfire is gone ({error!r})")
    finally:
        for process in [*programs.values(), dock]:
            if process:
                process.kill()


SCALE = "2"
if __name__ == "__main__":
    main()
