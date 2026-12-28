"""The scenes of dev/bench.sh, run inside its headless session.

usage: run.py SHELL_DIR WORK_DIR SHOTS_DIR|- [SCENE...]
"""

import json
import os
import signal
import socket
import statistics
import struct
import subprocess
import sys
import time

BIN, WORK, SHOTS, *CHOSEN = sys.argv[1:]
SECONDS = 1.2
ROUNDS = 3
SOFTWARE = ("llvmpipe", "softpipe", "swrast")

# Size and place of a window, on a screen of 1440x900, and what else is open.
SCENES = {
    # The dock's window starts at 749, the glass people see at about 830.
    "away": (800, 400, 300, 150, ()),
    "near-dock": (1000, 600, 200, 100, ()),
    "behind-all": (1440, 900, 0, 0, ()),
    "banners": (1000, 600, 200, 60, ("banners",)),
    "pane": (600, 500, 100, 150, ("pane",)),
    # Nothing moves but the title, ten times a second, as with a spinner in a terminal.
    "title": (1000, 600, 200, 60, ()),
}
TITLES = r'i=0; while :; do i=$((i+1)); printf "\033]2;Task %d\007" $i; sleep 0.1; done'
STILL_TITLE = r'printf "\033]2;Task\007"; sleep 60'


class Ipc:
    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(5)
        self.socket.connect(os.environ["WAYFIRE_SOCKET"])

    def _read(self, size):
        data = b""
        while len(data) < size:
            part = self.socket.recv(size - len(data))
            if not part:
                sys.exit("bench: Wayfire is gone")
            data += part
        return data

    def call(self, method, **data):
        message = json.dumps({"method": method, "data": data}).encode()
        self.socket.sendall(struct.pack("<I", len(message)) + message)
        reply = json.loads(self._read(struct.unpack("<I", self._read(4))[0]))
        if isinstance(reply, dict) and "error" in reply:
            sys.exit(f"bench: {method}: {reply['error']}")
        return reply


ipc = Ipc()


def views():
    return [view for view in ipc.call("window-rules/list-views") if view["mapped"]]


def wait_for(what, ready, seconds=10):
    end = time.monotonic() + seconds
    while not ready():
        if time.monotonic() > end:
            sys.exit(f"bench: waited too long for {what}")
        time.sleep(0.02)


def start(*command):
    return subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def stop(process):
    process.send_signal(signal.SIGTERM)
    process.wait(5)


def banners():
    """A stack of three from one app and one from another."""
    for app in ("Mail", "Mail", "Mail", "Calendar"):
        subprocess.run(
            ["gdbus", "call", "--session", "--dest", "org.freedesktop.Notifications",
             "--object-path", "/org/freedesktop/Notifications",
             "--method", "org.freedesktop.Notifications.Notify",
             app, "0", "", "A title", "Some text", "[]", "{'urgency': <byte 2>}", "0"],
            check=True, stdout=subprocess.DEVNULL)


def pane():
    """The command center: a click on the panel's status button."""
    subprocess.run(["wlrctl", "pointer", "move", "-3000", "-3000"], check=True)
    subprocess.run(["wlrctl", "pointer", "move", "1265", "15"], check=True)
    time.sleep(0.2)
    subprocess.run(["wlrctl", "pointer", "click"], check=True)
    wait_for("the command center", lambda: any(v["app-id"] == "lux-command-center" for v in views()), 3)


EXTRAS = {"banners": banners, "pane": pane}


def window(scene, how):
    width, height, x, y, _ = SCENES[scene]
    if scene == "title":
        script = TITLES if how == "moving" else STILL_TITLE
        process = start("foot", "--app-id", "bench-window", "-o", "csd.preferred=server", "sh", "-c", script)
    else:
        process = start(os.path.join(WORK, "window"), str(width), str(height), how)
    found = lambda: [view for view in views() if view["app-id"] == "bench-window"]
    wait_for("the window", found)
    ipc.call("window-rules/configure-view", id=found()[0]["id"],
             geometry={"x": x, "y": y, "width": width, "height": height})
    time.sleep(0.6)
    return process


def blurred_dock():
    """Whether sharp stripes behind the dock's left end come out soft."""
    test = start(os.path.join(WORK, "window"), "1440", "900", "still")
    wait_for("the window", lambda: any(view["app-id"] == "bench-window" for view in views()))
    view = next(view for view in views() if view["app-id"] == "bench-window")
    ipc.call("window-rules/configure-view", id=view["id"],
             geometry={"x": 0, "y": 0, "width": 1440, "height": 900})
    # The stripe that starts in the middle of the screen, along the dock's lower edge,
    # which has no icons.
    time.sleep(1.2)
    picture = subprocess.run(["grim", "-s", "1", "-t", "ppm", "-g", "700,884 40x1", "-"],
                             check=True, capture_output=True).stdout
    stop(test)
    row = picture[-40 * 3:]
    steps = [abs(row[i + 3 + c] - row[i + c]) for i in range(0, 39 * 3, 3) for c in range(3)]
    return max(steps) < 12


def measure(scene, first):
    """One scene with programs of its own: windows left from another change the result."""
    wait_for("an empty session", lambda: not views())
    if not ipc.call("lux-glass/state")["limit"]:
        sys.exit("bench: lux-glass isn't drawing")
    programs = [start(os.path.join(BIN, name)) for name in ("lux-shell", "lux-dock", "lux-notifications")]
    try:
        wait_for("the panel and the dock", lambda: {"lux-panel", "lux-dock"} <= {v["app-id"] for v in views()})
        if first and not blurred_dock():
            sys.exit("bench: the dock has no blur behind it, so the times would be too good")
        # The panes are drawn once out of sight, two seconds after the start.
        time.sleep(3)
        test = window(scene, "moving")
        for extra in SCENES[scene][4]:
            EXTRAS[extra]()
        time.sleep(0.8)
        ipc.call("bench/read")
        time.sleep(SECONDS)
        result = ipc.call("bench/read")
        result["fps"] = result["frames"] / SECONDS
        stop(test)
        if SHOTS != "-" and not os.path.exists(f"{SHOTS}/{scene}.png"):
            test = window(scene, "still")
            time.sleep(0.4)
            subprocess.run(["grim", f"{SHOTS}/{scene}.png"], check=True)
            stop(test)
        return result
    finally:
        for program in programs:
            stop(program)


def main():
    unknown = set(CHOSEN) - set(SCENES)
    if unknown:
        sys.exit(f"bench: no such scene: {', '.join(unknown)}; there are {', '.join(SCENES)}")
    renderer = ipc.call("bench/read")["renderer"]
    if any(name in renderer for name in SOFTWARE):
        sys.exit(f"bench: this draws in software ({renderer}), which says nothing about the GPU")
    print(f"{renderer}, 2880x1800 at scale 2, 120 Hz; {ROUNDS} rounds of {SECONDS} s, median (lowest-highest)")
    print(f"{'scene':12}{'GPU ms a frame':>20}{'CPU ms a frame':>20}{'Mpx a frame':>13}{'fps':>6}")
    results = {}
    for _ in range(ROUNDS):
        for scene in CHOSEN or SCENES:
            result = measure(scene, first=not results)
            results.setdefault(scene, []).append(result)
    for scene, rounds in results.items():
        def column(key):
            values = [result[key] for result in rounds]
            return f"{statistics.median(values):.2f} ({min(values):.2f}-{max(values):.2f})"
        megapixels = statistics.median(result["megapixels"] for result in rounds)
        fps = statistics.median(result["fps"] for result in rounds)
        print(f"{scene:12}{column('gpu'):>20}{column('cpu'):>20}{megapixels:>13.2f}{fps:>6.0f}", flush=True)


main()
