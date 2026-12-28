"""Drags windows by their title bars, with a real pointer, and does to them what may come at
the wrong moment: closing one while it's dragged, minimizing, the overview. Says whether
Wayfire is still there. In 2026-12 letting go of a window ended the session.

usage: dev/bench.sh --run python3 dev/bench/drag.py [ROUNDS]    (40 take about 45 seconds)
"""

import json
import os
import socket
import struct
import subprocess
import sys
import time

ROUNDS = int(sys.argv[1]) if len(sys.argv) > 1 else 40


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

    def call(self, method, **data):
        message = json.dumps({"method": method, "data": data}).encode()
        self.socket.sendall(struct.pack("<I", len(message)) + message)
        reply = json.loads(self.read(struct.unpack("<I", self.read(4))[0]))
        if isinstance(reply, dict) and "error" in reply:
            sys.exit(f"drag: {method}: {reply['error']}")
        return reply


ipc = Ipc()
BUSY = "i=0; while :; do i=$((i+1)); echo $i; sleep 0.03; done"


def open_window(name, x, y):
    process = subprocess.Popen(
        ["foot", "--app-id", name, "-o", "csd.preferred=server", "-o", "colors-dark.alpha=0.6", "sh", "-c", BUSY],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    end = time.monotonic() + 5
    while not find(name):
        if time.monotonic() > end:
            sys.exit("drag: no window")
        time.sleep(0.02)
    ipc.call("window-rules/configure-view", id=find(name)["id"], geometry={"x": x, "y": y, "width": 600, "height": 400})
    time.sleep(0.1)
    return process


def find(name):
    return next((v for v in ipc.call("window-rules/list-views") if v["app-id"] == name and v["mapped"]), None)


def button(mode):
    ipc.call("stipc/feed_button", combo="BTN_LEFT", mode=mode)


def drag(name, dx, dy, halfway=None):
    view = find(name)
    ipc.call("window-rules/focus-view", id=view["id"])
    x, y = view["geometry"]["x"] + 250, view["geometry"]["y"] + 15
    ipc.call("stipc/move_cursor", x=x, y=y)
    time.sleep(0.03)
    button("press")
    for step in range(1, 9):
        ipc.call("stipc/move_cursor", x=x + dx * step / 8, y=y + dy * step / 8)
        time.sleep(0.012)
        if step == 5 and halfway:
            halfway()
    button("release")


def main():
    done, moved = "the start", 0
    windows = {}
    try:
        for i, name in enumerate(("one", "two", "three")):
            windows[name] = open_window(name, 100 + 150 * i, 120 + 90 * i)
        for i in range(ROUNDS):
            way = 1 if i % 2 == 0 else -1
            for name in windows:
                done = f"round {i}, {name}"
                before = find(name)["geometry"]
                drag(name, 160 * way, 90 * way)
                time.sleep(0.01 * (i % 5))
                moved += find(name)["geometry"] != before
            if i % 4 == 1:
                done = f"round {i}, closing while dragged"
                drag("two", 60, 60, windows["two"].kill)
                windows["two"].wait()
                time.sleep(0.2)
                windows["two"] = open_window("two", 250, 210)
            if i % 4 == 3:
                done = f"round {i}, minimizing and the overview"
                view = find("three")["id"]
                ipc.call("wm-actions/set-minimized", view_id=view, state=True)
                drag("one", 40, 40)
                drag("one", -40, -40)
                ipc.call("wm-actions/set-minimized", view_id=view, state=False)
                ipc.call("expo/toggle")
                time.sleep(0.15)
                ipc.call("expo/toggle")
                time.sleep(0.4)
        ipc.call("window-rules/list-views")
    except (EOFError, OSError) as error:
        sys.exit(f"drag: Wayfire is gone after {done} ({error!r})")
    finally:
        for process in windows.values():
            process.kill()
    if moved < ROUNDS * 2:
        sys.exit(f"drag: only {moved} of {ROUNDS * 3} drags moved a window, so this says nothing")
    print(f"drag: Wayfire is still there, {moved} of {ROUNDS * 3} drags moved a window")


main()
