"""Drags a file from a Wayland window to X11 programs: to one that takes a drop a moment late, as
Wine does. Says whether the file came, and whether the program was told that it left after it was
dropped. In 2026-12 files dropped on Wine programs never arrived (the plugin lux-x11-drop).
Also what must stay: leaving without a drop is told, and a program may close on a drop.

usage: dev/bench.sh --xwayland --run python3 dev/bench/x11-drop.py [--without]

About 25 seconds. --without turns the plugin off, to see it fail.
"""

import json
import os
import socket
import struct
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
SOURCE = """
import sys, gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, Gio, Gtk

def open_window(app):
    drag = Gtk.DragSource(actions=Gdk.DragAction.COPY)
    files = Gdk.FileList.new_from_list([Gio.File.new_for_path("/tmp/a song.wav")])
    drag.connect("prepare", lambda *_: Gdk.ContentProvider.new_for_value(files))
    label = Gtk.Label(label="Drag me")
    label.add_controller(drag)
    Gtk.ApplicationWindow(application=app, child=label, default_width=400, default_height=300).present()

app = Gtk.Application(application_id="test.source", flags=Gio.ApplicationFlags.NON_UNIQUE)
app.connect("activate", open_window)
app.run([])
"""
FILE = "got file:///tmp/a%20song.wav"

connection = socket.socket(socket.AF_UNIX)
connection.settimeout(5)
connection.connect(os.environ["WAYFIRE_SOCKET"])


def read(size):
    data = b""
    while len(data) < size:
        part = connection.recv(size - len(data))
        if not part:
            sys.exit("x11-drop: Wayfire is gone")
        data += part
    return data


def call(method, **data):
    message = json.dumps({"method": method, "data": data}).encode()
    connection.sendall(struct.pack("<I", len(message)) + message)
    reply = json.loads(read(struct.unpack("<I", read(4))[0]))
    if isinstance(reply, dict) and "error" in reply:
        sys.exit(f"x11-drop: {method}: {reply['error']}")
    return reply


def place(name, x, y):
    end = time.monotonic() + 20
    while time.monotonic() < end:
        for view in call("window-rules/list-views"):
            if view["mapped"] and view["app-id"] == name and view["role"] == "toplevel":
                call("window-rules/configure-view", id=view["id"], geometry={"x": x, "y": y, "width": 400, "height": 300})
                time.sleep(0.4)
                return
        time.sleep(0.05)
    sys.exit(f"x11-drop: no window of {name}")


def gone(name):
    while any(view["app-id"] == name for view in call("window-rules/list-views")):
        time.sleep(0.05)


def move(x, y):
    call("stipc/move_cursor", x=x, y=y)
    time.sleep(0.02)


def button(mode, name="BTN_LEFT"):
    call("stipc/feed_button", combo=name, mode=mode)


def drag(*ways):
    """From the source to each of these places. The button is still down after it."""
    x, y = 250, 280
    move(x, y)
    button("press")
    for to_x, to_y in ways:
        for step in range(1, 21):
            move(x + (to_x - x) * step / 20, y + (to_y - y) * step / 20)
        x, y = to_x, to_y
        time.sleep(0.2)


failures = 0


def check(what, came, wanted):
    global failures
    failures += came != wanted
    print(f"{what}: {'ok' if came == wanted else f'FAILED ({came})'}", flush=True)


if "--without" in sys.argv:
    plugins = call("wayfire/get-config-option", option="core/plugins")["value"]
    call("wayfire/set-config-options", **{"core/plugins": plugins.replace("lux-x11-drop ", "")})

# Beside is the source itself: over no window at all, a drag keeps the last one.
OVER, BESIDE = (1000, 280), (150, 220)
with tempfile.TemporaryDirectory() as folder:
    program = os.path.join(folder, "x11-drop")
    subprocess.run(["cc", os.path.join(HERE, "x11-drop.c"), "-o", program, "-lxcb"], check=True)
    source = None

    def new_source():
        """Also after a drag whose end wlroots tells nobody: GTK starts no other from that window."""
        global source
        if source:
            source.terminate()
            source.wait()
            gone("test.source")
        source = subprocess.Popen([sys.executable, "-c", SOURCE], env=dict(os.environ, GDK_BACKEND="wayland"),
                                  stderr=subprocess.DEVNULL)
        place("test.source", 50, 150)

    def start(*arguments):
        gone("x11-drop")
        output = open(os.path.join(folder, "output"), "w+")
        process = subprocess.Popen([program, *arguments], stdout=output)
        place("x11-drop", 800, 150)
        return process, output

    def heard(output, seconds=0.6):
        time.sleep(seconds)
        output.seek(0)
        lines = output.read().splitlines()
        output.seek(0)
        output.truncate()
        return lines

    try:
        new_source()
        target, output = start()
        for number in range(3):
            drag(OVER)
            button("release")
            check(f"dropped {number + 1}", heard(output), ["entered", "dropped", FILE])
        drag(OVER, BESIDE)
        button("release")
        check("left without a drop", heard(output), ["entered", "left"])
        drag(OVER, BESIDE, OVER)
        button("release")
        check("left and came back", heard(output), ["entered", "left", "entered", "dropped", FILE])
        drag(OVER)
        button("press", "BTN_RIGHT")
        button("release")
        time.sleep(0.3)
        button("release", "BTN_RIGHT")
        check("dropped with another button held", heard(output), ["entered", "dropped", FILE])
        target.terminate()
        target.wait()
        for number, held in enumerate((False, True, False)):
            new_source()
            target, output = start("closes")
            drag(OVER)
            if held:
                button("press", "BTN_RIGHT")
            button("release")
            lines = heard(output)
            if held:
                move(*BESIDE)
                button("release", "BTN_RIGHT")
            check(f"closed on a drop {number + 1}", lines, ["entered", "dropped"])
            target.wait(5)
        new_source()
        target, output = start()
        drag(OVER)
        button("release")
        check("dropped after that", heard(output), ["entered", "dropped", FILE])
        target.terminate()
        call("window-rules/list-views")
        print("Wayfire is still there")
    finally:
        source.terminate()
sys.exit(failures > 0)
