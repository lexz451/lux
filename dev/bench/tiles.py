"""App icons on tiles (shell/src/tiles): installs, changes and removes apps of its own in the
session's folders, runs lux-tiles as systemd would, and looks at the screen whether the dock,
Cmd+Tab and notifications follow without a restart. Also that the symbols, folders and files are found (theme/build-symbols.sh), that folders and the trash in open programs follow the accent color, that whoever picked an icon theme
keeps it, and that lux-tiles touches no home from outside a session of Lux's.

usage: dev/bench.sh --shell DIR --run python3 dev/bench/tiles.py DIR [--shots DIR]

DIR has the shell's programs, shell/target/debug for one. Needs theme/build, with the symbols.
"""

import os
import re
import shutil
import subprocess
import sys
import time

import switcher
from switcher import ipc, key, open_window, tap, wait

SHELL = os.path.realpath(sys.argv[1])
SHOTS = sys.argv[3] if sys.argv[2:3] == ["--shots"] else None
DATA = os.environ["XDG_DATA_HOME"]
THEME = f"{DATA}/icons/Tiles"
assert DATA.startswith("/tmp/") and "/tmp/" in os.environ["DBUS_SESSION_BUS_ADDRESS"], "not in dev/bench.sh"
PURPLE, BLUE, PINK, ORANGE = (130, 80, 255), (40, 140, 220), (220, 80, 170), (255, 120, 0)
# How much of the square around it a shape fills.
CIRCLE, TILE = (0.70, 0.83), (0.87, 1.0)
failed = []
running = []


def check(what, good):
    print(("ok      " if good else "FAILED  ") + what, flush=True)
    if not good:
        failed.append(what)


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    # In one step, as package managers do.
    with open(path + ".new", "w") as file:
        file.write(text)
    os.rename(path + ".new", path)


def icon(path, color):
    """A plain circle: on a tile, its color goes into the corners."""
    put(path, "<svg xmlns='http://www.w3.org/2000/svg' width='128' height='128'>"
              f"<circle cx='64' cy='64' r='60' fill='rgb{color}'/></svg>")


def app(name, icon_name):
    put(f"{DATA}/applications/{name}.desktop",
        f"[Desktop Entry]\nType=Application\nName={name}\nExec=true\nIcon={icon_name}\n")


def tiles(**env):
    return subprocess.run([f"{SHELL}/lux-tiles"], capture_output=True, text=True, timeout=60,
                          env={**os.environ, **env})


def picture():
    data = subprocess.run(["grim", "-o", "HEADLESS-1", "-t", "ppm", "-"], capture_output=True, check=True).stdout
    kind, size, most, pixels = data.split(b"\n", 3)
    assert kind == b"P6" and most == b"255"
    width, height = map(int, size.split())
    return width, height, pixels


def shape(color, part=(0.0, 1.0)):
    """How much of the square around this color is it, in a part of the screen: its top and
    bottom, and maybe its left and right. None without it."""
    width, height, pixels = picture()
    first, last = (int(width * at) // 2 * 2 for at in (part[2:] or (0, 1)))
    rows, left, right, count = [], width, 0, 0
    for y in range(int(height * part[0]), int(height * part[1]), 2):
        line = pixels[y * width * 3:(y + 1) * width * 3]
        # The first channel sorts out nearly all: Python is slow at pixels.
        reds = [x for x in range(first, last, 2) if abs(line[3 * x] - color[0]) < 5]
        found = [x for x in reds if all(abs(line[3 * x + c] - color[c]) < 5 for c in (1, 2))]
        if len(found) > 4:
            rows.append(y)
            left, right, count = min(left, found[0]), max(right, found[-1]), count + len(found)
    if len(rows) < 8:
        return None
    return count / (((right - left) / 2 + 1) * ((rows[-1] - rows[0]) / 2 + 1))


DOCK, TOP = (0.9, 1.0), (0.0, 0.5)
# The two windows of accents(), and how much a folder's front fills.
LEFT, RIGHT, FOLDER = (0.1, 0.8, 0.0, 0.5), (0.1, 0.8, 0.5, 1.0), (0.8, 1.0)


def becomes(what, color, wanted, part=DOCK, seconds=5):
    end, got = time.monotonic() + seconds, None
    while time.monotonic() < end:
        got = shape(color, part)
        if (got is None) if wanted is None else (got is not None and wanted[0] < got <= wanted[1]):
            return check(what, True)
        time.sleep(0.1)
    check(f"{what} (it fills {got})", False)


def start(program):
    log = open(f"{DATA}/{program}.log", "w")
    running.append(subprocess.Popen([f"{SHELL}/{program}"], stdout=log, stderr=log))
    return running[-1]


def setting(*command):
    done = subprocess.run(["gsettings", *command, "org.gnome.desktop.interface", "icon-theme",
                           *(["Adwaita"] if command == ("set",) else [])], capture_output=True, text=True, check=True)
    return done.stdout.strip()


def shot(name):
    if SHOTS:
        os.makedirs(SHOTS, exist_ok=True)
        subprocess.run(["grim", "-o", "HEADLESS-1", f"{SHOTS}/{name}.png"], check=True)


def drawn(accent, name, which):
    """A color in one of the theme's drawings."""
    with open(f"theme/build/icons/Tiles/accents/{accent}/{name}.svg") as file:
        color = re.findall('(?:fill|stop-color)="#([0-9a-f]{6})"', file.read())[which]
    return tuple(int(color[at:at + 2], 16) for at in (0, 2, 4))


WINDOW = """
import sys, gi
gi.require_version("Gtk", sys.argv[1])
from gi.repository import GLib, Gtk
GLib.set_prgname("test.gtk" + sys.argv[1][0])
three = sys.argv[1] == "3.0"
def show(app):
    window = Gtk.ApplicationWindow(application=app, default_width=300, default_height=300)
    image = Gtk.Image(icon_name="folder", pixel_size=128)
    window.add(image) if three else window.set_child(image)
    window.show_all() if three else window.present()
app = Gtk.Application(application_id="test.gtk" + sys.argv[1][0])
app.connect("activate", show)
app.run()
"""


def accents():
    """Open programs, whose folders change with the accent color."""
    for version, x in ("4.0", 100), ("3.0", 900):
        log = open(f"{DATA}/gtk{version}.log", "w")
        running.append(subprocess.Popen([sys.executable, "-c", WINDOW, version], stdout=log, stderr=log))
        name = "test.gtk" + version[0]
        def window():
            return next((v for v in ipc.call("window-rules/list-views") if v["app-id"] == name and v["mapped"]), None)
        wait(name, window)
        ipc.call("window-rules/configure-view", id=window()["id"],
                 geometry={"x": x, "y": 200, "width": 300, "height": 300})
    time.sleep(1)
    os.makedirs(f"{DATA}/Trash/files", exist_ok=True)
    os.makedirs(f"{DATA}/Trash/info", exist_ok=True)
    becomes("the trash is empty", drawn("blue", "user-trash-full", -1), None)
    put(f"{DATA}/Trash/info/old.txt.trashinfo", "[Trash Info]\nPath=/tmp/old.txt\nDeletionDate=2026-01-01T00:00:00\n")
    put(f"{DATA}/Trash/files/old.txt", "old")
    # The can itself, lighter than anything else in the dock.
    can = (0.4, 0.95)
    becomes("the trash fills", drawn("blue", "user-trash-full", -1), can)
    before = [process.pid for process in running if process.poll() is None]
    for accent in "pink", "green", "slate":
        subprocess.run(["gsettings", "set", "org.gnome.desktop.interface", "accent-color", accent], check=True)
        changed = time.monotonic()
        becomes(f"folders in a GTK 4 window turn {accent}", drawn(accent, "folder", 1), FOLDER, LEFT)
        becomes("and in a GTK 3 one", drawn(accent, "folder", 1), FOLDER, RIGHT)
        becomes("and the full trash", drawn(accent, "user-trash-full", -1), can)
        print(f"        all of it after {time.monotonic() - changed:.1f} s", flush=True)
        shot(f"accent-{accent}")
    # Faster than the reload takes.
    for accent in "red", "teal", "purple":
        subprocess.run(["gsettings", "set", "org.gnome.desktop.interface", "accent-color", accent], check=True)
    for part in LEFT, RIGHT:
        becomes("after three at once, the last", drawn("purple", "folder", 1), FOLDER, part)
    time.sleep(0.5)
    asked = ["gsettings", "get", "org.gnome.desktop.interface", "icon-theme"]
    check("the setting is as it was", subprocess.run(asked, capture_output=True, text=True).stdout.strip() == "'Tiles'")
    check("without a restart", before == [process.pid for process in running if process.poll() is None])
    for process in running[-2:]:
        process.terminate()
        process.wait(5)
    del running[-2:]


def symbols_found():
    """What GTK takes for a few icons, with the tiles in one folder and the symbols in another."""
    ask = """
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, Gio, Gtk
Gtk.init()
theme = Gtk.IconTheme.get_for_display(Gdk.Display.get_default())
for name, way in ("go-next-symbolic", 1), ("go-next-symbolic", 2), ("face-sad-symbolic", 1), ("by-name", 1):
    print(theme.lookup_icon(name, None, 64, 1, way, 0).get_file().get_path())
kinds = "application/pdf", "text/x-unheard-of", "inode/directory", "application/vnd.oasis.opendocument.text"
icons = [Gio.content_type_get_icon(kind) for kind in kinds]
icons += [Gio.ThemedIcon.new_with_default_fallbacks("folder-download"), Gio.ThemedIcon.new_with_default_fallbacks("drive-harddisk-usb")]
where = lambda icon: theme.lookup_by_gicon(icon, 64, 1, 1, 0).get_file().get_path()
for icon in icons + [Gio.content_type_get_symbolic_icon("inode/directory")]:
    print(where(icon))
# Every type there is, by GTK's way (all names in one theme, then the next) and by Files',
# which takes the first name that any theme has.
first = lambda icon: theme.lookup_icon(next(name for name in icon.get_names() if theme.has_icon(name)), None, 64, 1, 1, 0).get_file().get_path()
kinds = [kind for kind in Gio.content_types_get_registered() if not kind.startswith("x-content/")]
others = [kind for kind in kinds if not all(any(part in way(Gio.content_type_get_icon(kind)) for part in ("/Tiles/files/", "/Tiles/accent/")) for way in (where, first))]
print(len(kinds), "types,", len(others), "with another look", *others)
"""
    found = subprocess.run([sys.executable, "-c", ask], capture_output=True, text=True, timeout=20)
    lines = found.stdout.splitlines() or [found.stderr[-300:]] * 12
    wanted = [("a symbol", "Tiles/symbolic/go-next-symbolic.svg"),
              ("its mirrored one", "Tiles/symbolic/go-next-symbolic-rtl.svg"),
              ("a rare symbol", "Tiles/symbolic/face-sad-symbolic.svg"), ("an app", "/data/icons/Tiles/")]
    wanted += [("a PDF", "Tiles/files/application-pdf.svg"), ("an unknown text", "Tiles/files/text-x-generic.svg"),
               ("a folder", "Tiles/accent/inode-directory.svg"), ("a letter", "Tiles/files/application-vnd.oasis.opendocument.text.svg"),
               ("Downloads", "Tiles/accent/folder-download.svg"), ("a USB disk", "Tiles/files/drive-harddisk-usb.svg")]
    wanted += [("a folder's symbol", "Tiles/symbolic/"), ("of all", " 0 with another look")]
    return [(what, end, line) for (what, end), line in zip(wanted, lines)]


try:
    # Lux's default for the icon theme, as install-dev.sh puts it there.
    schemas = f"{DATA}/glib-2.0/schemas"
    os.makedirs(schemas)
    for file in ("/usr/share/glib-2.0/schemas/org.gnome.desktop.enums.xml",
                 "/usr/share/glib-2.0/schemas/org.gnome.desktop.interface.gschema.xml",
                 "theme/build/gschema/23_lux-icons.gschema.override"):
        shutil.copy(file, schemas)
    subprocess.run(["glib-compile-schemas", schemas], check=True)
    check("the theme is the default", setting("get") == "'Tiles'")

    # The symbols where the image has them, in the system's folder. lux-tiles makes the rest
    # of the theme in the user's.
    system = f"{DATA}/system"
    shutil.copytree("theme/build/icons/Tiles", f"{system}/icons/Tiles", symlinks=True)
    # As installing it there does.
    subprocess.run(["gtk-update-icon-cache", "-q", "-f", f"{system}/icons/Tiles"], check=True)
    os.environ["XDG_DATA_DIRS"] = f"{system}:{os.path.realpath('apps/build/prefix/share')}:" + \
        os.environ.get("XDG_DATA_DIRS", "/usr/local/share:/usr/share")
    os.symlink(os.path.realpath("apps/build/prefix/share/icons/MoreWaita"), f"{system}/icons/MoreWaita")

    # GTK asks the settings portal, whose GTK part needs the display to start. lux-bridge
    # answers it too, as in a session.
    for file in ("lux-portals.conf", "lux.portal"):
        where = "xdg-desktop-portal" + ("/portals" if file == "lux.portal" else "")
        os.makedirs(f"{DATA}/{where}", exist_ok=True)
        shutil.copy(f"session/portals/{file}", f"{DATA}/{where}")
    shutil.copytree("theme/build/accents", f"{DATA}/lux/accents")
    start("lux-bridge")
    subprocess.run(["dbus-update-activation-environment", "WAYLAND_DISPLAY"], check=True)
    ask = ["gdbus", "call", "--session", "--dest", "org.freedesktop.portal.Desktop", "--object-path",
           "/org/freedesktop/portal/desktop", "--method", "org.freedesktop.portal.Settings.ReadOne",
           "org.gnome.desktop.interface", "icon-theme"]
    wait("the portal", lambda: "Tiles" in subprocess.run(ask, capture_output=True, text=True).stdout, 15)

    # A pretended home, so that a mistake here can't reach the real one either.
    home = f"{DATA}/home"
    os.makedirs(home)
    for what, env in {
        "outside of Lux": {"LUX_NESTED": ""},
        "nested, with the user's own folder": {"XDG_DATA_HOME": f"{home}/.local/share"},
    }.items():
        done = tiles(HOME=home, **env)
        check(f"does nothing {what}", done.returncode != 0 and not os.listdir(home) and not os.path.exists(THEME))

    icon(f"{DATA}/icons/hicolor/scalable/apps/by-name.svg", PURPLE)
    icon(f"{DATA}/elsewhere/icon.svg", PINK)
    app("by-name", "by-name")
    app("by-path", f"{DATA}/elsewhere/icon.svg")
    # As Settings' pages have.
    icon(f"{DATA}/icons/hicolor/symbolic/apps/page-symbolic.svg", PURPLE)
    app("page", "page-symbolic")
    put(f"{os.environ['XDG_CONFIG_HOME']}/lux/dock.ini",
        "[dock]\npinned=by-name.desktop;by-path.desktop;later.desktop;\nhide=never\nmagnify=false\ntrash=true\n")
    done = tiles()
    check("the first run: " + done.stdout.strip(), done.returncode == 0 and done.stdout.startswith("drew "))
    symbols = [file for _, _, files in os.walk(THEME) for file in files if "symbolic" in file]
    check("a symbol gets no tile", not symbols)
    link = f"{THEME}/accent"
    check("folders have the color set", os.path.realpath(link) == f"{system}/icons/Tiles/accents/blue")
    done = tiles()
    check("the second has nothing to do", done.returncode == 0 and not done.stdout)
    for what, wanted, found in symbols_found():
        check(f"{what} is {wanted}" + ("" if wanted in found else f", not {found}"), wanted in found)
    dock = start("lux-dock")
    wait("the dock", lambda: any(v["app-id"] == "lux-dock" and v["mapped"] for v in ipc.call("window-rules/list-views")))
    becomes("a tile in the dock", PURPLE, TILE)
    becomes("a tile for an icon given as a file", PINK, TILE)
    shot("dock")

    accents()

    app("later", "later")
    icon(f"{DATA}/icons/hicolor/scalable/apps/later.svg", ORANGE)
    tiles()
    becomes("an app installed later gets its tile", ORANGE, TILE)
    icon(f"{DATA}/icons/hicolor/scalable/apps/by-name.svg", BLUE)
    tiles()
    becomes("a changed icon shows", BLUE, TILE)
    becomes("the old one doesn't", PURPLE, None)

    # Cmd+Tab has a card with the icon for each app that has windows.
    open_window("window", "by-name")
    open_window("other", "by-path")
    time.sleep(0.5)
    key(switcher.CMD, True)
    tap("KEY_TAB")
    wait("the cards", lambda: switcher.state()["shown"])
    becomes("a tile in Cmd+Tab", BLUE, TILE, (0.3, 0.75))
    shot("switcher")
    key(switcher.CMD, False)
    icon(f"{DATA}/icons/hicolor/scalable/apps/by-name.svg", PURPLE)
    tiles()
    becomes("the dock follows with windows open", PURPLE, TILE)
    time.sleep(0.5)
    key(switcher.CMD, True)
    tap("KEY_TAB")
    wait("the cards", lambda: switcher.state()["shown"])
    becomes("Cmd+Tab has the new one too", PURPLE, TILE, (0.3, 0.75))
    key(switcher.CMD, False)
    for name in ("window", "other"):
        switcher.close_window(name)

    start("lux-notifications")
    time.sleep(1)
    subprocess.run(["notify-send", "-h", "string:desktop-entry:by-path", "Hello", "From an app"], check=True)
    becomes("a tile in a notification, for an icon given as a file", PINK, TILE, TOP)
    shot("notification")

    for file in ("applications/later.desktop", "icons/hicolor/scalable/apps/later.svg"):
        os.remove(f"{DATA}/{file}")
    tiles()
    becomes("a removed app is gone", ORANGE, None)
    left = [file for _, _, files in os.walk(THEME) for file in files if file.startswith("later")]
    check("and so is its tile", not left)

    # Someone who picked a theme of their own.
    setting("set")
    becomes("another theme shows at once", PURPLE, CIRCLE)
    becomes("also for an icon given as a file", PINK, CIRCLE)
    tiles()
    check("lux-tiles leaves the choice alone", setting("get") == "'Adwaita'")
    setting("reset")
    becomes("back to the tiles", PURPLE, TILE)
    check("the dock is still the same process", dock.poll() is None)
finally:
    for process in [*running, *switcher.programs.values()]:
        process.terminate()
    for process in running:
        process.wait(5)
print("tiles: " + (f"{len(failed)} failed: {failed}" if failed else "all fine"))
sys.exit(bool(failed))
