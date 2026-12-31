# dev

Scripts for working on Lux in a nested session that stays open: Wayfire runs
in a window on the host desktop, and changes show up in it without
restarting.

```sh
dev/nested.sh              # open it
dev/reload.sh --watch      # in another terminal: rebuild and apply on every change
dev/reload.sh              # or once, by hand
```

- `check-calendars.py`: why the calendar app shows nothing, for the `luxdev` session, where it's
  installed as `check-calendars`. Prints states and numbers, no names or events.
- `bin/vicinae`: the nested session's Vicinae (see below).
- `nested.sh` builds the shell, the theme and the compositor, then opens
  the Wayfire `compositor/build.sh` built, with `lux-shell` in a loop: when
  the panel exits, the newest build starts. `nested.sh --running` tells whether this
  folder's session is open.
- `reload.sh` builds in the `lux-dev` toolbox (shell, theme, compositor),
  copies the styles into `.dev-data/lux/`, with `.dev-config/gtk-4.0/gtk.css` a
  link to Lux's, writes `.dev-config/wayfire.ini` from
  `session/wayfire.ini` plus the generated `[lux-decoration]` section
  (Wayfire reloads it on change), and stops the panel and the other programs so
  the loops restart them (picking up `gtk.css`). It stops only what this folder's
  session started, by the PIDs noted in `.dev-data/pids/`. `--watch` polls `shell/`, `theme/`,
  `compositor/plugins/` and `session/wayfire.ini` every second. A running
  Wayfire keeps its plugins, so after a plugin change close the session and
  run `nested.sh` again.

`bench.sh` measures how long Wayfire's frames take while a window moves near and behind the
panel, the dock, banners and the command center, or only a window's title changes: on the real GPU, in a headless session
of its own, with nothing on the host's screen. It needs a release build of the shell. All scenes
take about two minutes; name one to run only that (`dev/bench.sh near-dock`). `--shots DIR` also saves
a picture of each, to compare looks before and after a change, `--prefix` and `--shell` take
another build, and `--run COMMAND` runs something else in there. It refuses to measure when Wayfire
draws in software or the dock has no blur: both give times that are wrong or too good. When the
toolbox's Mesa doesn't know the GPU, it uses the host's.

`dev/bench.sh --run python3 dev/bench/drag.py` drags windows with a real pointer in that session, closes
and minimizes them in between, and says whether Wayfire is still there (45 seconds). Run it after a
change to a plugin that follows the scene: `lux-glass`, `lux-move`, `lux-minimize`.

`dev/bench.sh --shell shell/target/debug --run python3 dev/bench/switcher.py --shell shell/target/debug` presses Cmd+Tab there in all
the ways that could go wrong (windows that close, a drag, the lock screen, a screen that goes), at scale 2 and 1, about two
minutes. After each case no app may be left with a key down: most windows are `client.c`, which says what it's told. Run it after a
change to `lux-switcher` or `lux-glass`. `--scale 2` or names of cases run only those, so that parts can run side by side: four
take half a minute;
`--shots DIR` saves pictures. `--time` says how soon the screen changes after the key and what the cards cost, `--time-old` the same for
Wayfire's own switcher: about a minute each, with nothing else using the GPU, not even a browser.

`dev/bench.sh --xwayland --shell shell/target/debug --run python3 dev/bench/keys.py` holds Shift, Ctrl, Alt and Cmd
around drags and a change of an option, and checks that no app is left with a key down or is told of one too many
(half a minute). Run it after a change to `lux-mac-keys`, and with a new Wayfire or wlroots. `--without` shows what
they do without the plugin.

`dev/bench.sh --run python3 dev/bench/paste.py` pastes into a terminal there, with its menu and with the
keyboard (15 seconds). Run it after a change to `lux-menu-paste` or `lux-mac-keys`, and with a new Wayfire or wlroots.

`dev/bench.sh --xwayland --shell shell/target/debug --run python3 dev/bench/x11-tray.py shell/target/debug` starts a Windows program with a
tray icon: that it shows, its clicks and menu work, and the keyboard stays where it was (35 seconds). Run it after a change to
`shell/src/tray`, `lux-x11-menus` or `apps/build-xembsni.sh`, and with a new Wayfire, wlroots or Wine.

`dev/bench.sh --xwayland --run python3 dev/bench/x11-paste.py` copies in a Wayland program and pastes in X11 ones,
also in a Windows program if the host has Wine and the toolbox `mingw64-gcc` (40 seconds). Run it after a change to
`lux-x11-paste`, and with a new Wayfire, wlroots or Wine. `--without` at its end turns the plugin off, to see it fail.
`--xwayland` has to come first: the session has no X11 programs otherwise.

`dev/bench.sh --xwayland --run python3 dev/bench/x11-drop.py` drags a file from a Wayland window to an X11 program that takes it a
moment late, as Wine does (25 seconds). Run it after a change to `lux-x11-drop`, and with a new Wayfire or wlroots. `--without`
turns the plugin off, to see it fail.

`dev/bench.sh --shell shell/target/debug --run python3 dev/bench/tiles.py shell/target/debug` installs, changes and removes
apps there and looks at the screen whether the dock, Cmd+Tab and notifications have their tiles without a restart, that folders in open GTK 4 and
GTK 3 windows and the trash follow the accent color, that no file type has another theme's look, that a picked icon theme
stays, and that `lux-tiles` touches no home from outside (15 seconds). Run it after a change to `shell/src/tiles` or
`shell/src/icons.rs`. `--shots DIR` at its end saves pictures.

`dev/bench.sh --shell shell/target/debug --run python3 dev/bench/groups.py shell/target/debug` opens and closes a stack of twelve
notifications, says how evenly the pictures came, and clicks the cards' small buttons (25 seconds). Run it after a change to
`shell/src/notifications`, `shell/src/shift.rs` or `lux-glass`. `--shots DIR` at its end saves pictures, `--no-glass` leaves the compositor's blur out.

`dev/bench.sh --shell shell/target/debug --run python3 dev/bench/playing.py shell/target/debug` plays with a made-up gamepad and
a made-up guitar, in a PipeWire of its own, and looks whether `lux-bridge` would keep the screen on (30 seconds). Run it after a
change to `shell/src/bridge/playing`, and with a new PipeWire or WirePlumber.

`dev/bench.sh --run python3 dev/bench/amplitube.py` starts `session/lux-amplitube` twice in all the ways it may happen, with
stand-ins for Wine and AmpliTube (10 seconds). Run it after a change to that script.

`dev/bench.sh --run python3 dev/bench/topbar.py` clicks through the top bar and its panes there, at scales 2 and 1
(about three minutes; `--scale 1` or names of cases for a part, which can run side by side). NetworkManager,
UPower, logind, music players, tray icons, the weather and the programs it starts are made up (`dev/bench/fake.py`), so it can choose Power Off. Run it after a change to the panel.
Its pictures (`--shots DIR`) have Lux's symbols after `theme/build-symbols.sh`.

`dev/bench.sh --run python3 dev/bench/pane-keys.py shell/target/release` presses the keys for the command center and the
notifications, with Mac shortcuts and without (`--mode mac` or `other` for one, half a minute each): on two screens,
on the lock screen, over an open menu, and changed in Settings.

How the nested session is kept apart from the host desktop:

- It never locks, blanks or asks for passwords: `session/lux-lock` only
  prints there (Ctrl+Alt+Q), and nothing starts the idle watch or the polkit
  agent, which would register for your real login session.

- `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_STATE_HOME` point at
  `.dev-config/`, `.dev-data/` and `.dev-data/state/`, so nothing is written to
  your own config, data or state.
- `XDG_DATA_DIRS` starts with the folder of Lux's GTK 3 theme
  (`.dev-data/lux/gtk3`), then your `~/.local/share`, read only: GTK takes the
  icon theme name from the host desktop's settings, and a theme installed
  there would otherwise be missing.
- GNOME settings are the session's own (`.dev-config/dconf`, written through
  its own D-Bus bus), so changing them doesn't touch the host desktop's.
  `nested.sh` sets the dark style there at the start, and
  `LUX_NESTED=1`, without which `lux-bridge` (mouse,
  touchpad and keyboard settings, accent color) does nothing and the panel's
  process shows Lux's own wallpaper. To try others:
  `dev/in-nested.sh gsettings set org.gnome.desktop.interface accent-color teal`,
  or `org.gnome.desktop.background picture-uri file:///...`.
- Apps started with `dev/in-nested.sh` can't ask the settings portal, as it
  runs in the session's own user namespace: they stay light and blue, as an app
  does that ignores the style. Lux's own
  programs, and apps opened from the dock or Vicinae, follow the settings.
- `lux-tiles` looks for new apps every 5 seconds, in place of systemd, and writes to `.dev-data/icons/Tiles`,
  where `dev/reload.sh` puts the symbols.
- `lux-weather` runs too, with a cache of its own (`.dev-data/cache`). `lux-events` doesn't:
  it would start Evolution Data Server, which keeps files in your own `~/.cache`.
- `LUX_SESSION` stays unset, so Sleep, Restart and Power Off only print what they
  would do, the power button stays the host's, and do not disturb is only kept in
  memory. Restart and Power Off do close the apps in the session first, and Log Out
  ends it.
- The command center's other controls act on your machine for real, nested
  too: volume, screen and keyboard brightness, Wi-Fi, Bluetooth, power mode
  and airplane mode share the host's audio, backlights and system services.
- The session has its own D-Bus session bus (`dbus-run-session`), so the
  panel's tray shows only apps started inside it, not your desktop's. Its
  accessibility bridge is off (`GTK_A11Y=none`), since that service can't
  start on a private bus. `end-bus.sh` ends the bus and what it started (the
  desktop portal and its helpers) with the session. It finds them by the
  bus's address, so the host's own are never touched.
- One nested session for each folder with the repo. Another Wayfire of the same user,
  such as a test's or another folder's, is left alone.

Inside, Alt stands in for Super, which the host desktop keeps, also as Cmd: Ctrl+Alt+Enter
opens a terminal (Ptyxis), Ctrl+Down the workspaces, Ctrl+Up all windows. Vicinae, on
Super+Space in a real session, is on Alt+Shift+Space here, because GNOME also
keeps Alt+Space. The next keyboard layout is on Ctrl+Alt+Space.

The media keys reach the host desktop before the nested session, so try the
OSD with the command that does the same (it changes the host's real volume or
brightness):
`dev/in-nested.sh shell/target/debug/lux-shell volume up`.

Screenshots and recordings: Alt+Shift+3, 4 and 5, since the host desktop
keeps Print (GNOME also keeps Alt+Ctrl+Escape: stop from the panel, or with
`dev/in-nested.sh shell/target/debug/lux-capture stop`). They're saved in
your own Pictures and Videos, as the session shares your home folder. Run
`apps/build-satty.sh` once for the editor. The `lux-capture` plugin needs a
session opened after it was built.

Notifications sent on the session's own bus show up in it, not on the host:
`dev/in-nested.sh notify-send -A reply=Reply "Hello" "From the nested session"`.

Vicinae, the launcher, needs to be kept apart from a Vicinae you may run on
the host:
- Its socket lives in `$XDG_RUNTIME_DIR`, which the toolbox shares with the
  host, so every `vicinae` call in the session goes through `dev/bin/vicinae`.
  That wrapper gives it `.dev-data/runtime/` instead. `dev/nested.sh` stops
  its server when the session ends.
- Its input helper opens all keyboards and mice, which are the host's too. The wrapper hides them
  from it, so snippets don't work there.
- Its server is Lux's own build when `apps/build-vicinae.sh` made one, else the
  packaged one, as in a real session.
- Its power commands (power off, reboot, sleep) are off in the nested
  session (`.dev-config/vicinae/nested.json`): the system bus is the host's.

`dev/in-nested.sh gnome-text-editor -s` gives a libadwaita app to check
header bars with. Close the window to end it.

Start apps from the toolbox inside the session, on its display and bus,
with `dev/in-nested.sh`. For the tray: nm-applet (a real tray app, showing
your actual network), or the test app, which puts a sun icon there (left
click switches it to a moon, right click opens its menu; Ctrl+C removes it):

```sh
dev/in-nested.sh nm-applet --indicator
toolbox run -c lux-dev sh -c 'cd shell && cargo build --example tray-test'
dev/in-nested.sh shell/target/debug/examples/tray-test
```

## Windows music programs

`dev/asio-test.c` opens WineASIO as AmpliTube does, runs with a chosen load and says which
buffer and rate it got, whether cycles came late, and whether it lived through a change of the
buffer. It needs the real session, for the real interface, and plays silence:

```sh
toolbox run -c lux-dev sudo dnf install --setopt=install_weak_deps=False wine-devel mingw64-gcc
apps/build-wineasio.sh
toolbox run -c lux-dev x86_64-w64-mingw32-gcc -O2 -o .dev-config/asio-test.exe dev/asio-test.c \
    -lole32 -ladvapi32 -luuid
session/lux-amplitube --exec "$PWD/.dev-config/asio-test.exe" 40 50    # 40 seconds, half of each cycle
journalctl --user -t lux-amplitube -e
```

With `loop` as the third argument it measures the round trip: `--exec "$PWD/.dev-config/asio-test.exe" 24 0 loop`. That
needs a cable from the interface's first output to its first input. Close AmpliTube, turn direct monitoring off and take the
headphones off before, or the sound goes round in circles.

## The lock screen

```sh
dev/check-lock.sh               # all of it, about a minute and a half
dev/check-lock.sh screens kill  # only these
```

It does to the lock screen what may go wrong: wrong passwords, a PAM module that crashes or hangs, killing
or freezing the locker, screens that come and go, a fingerprint reader that fails, screen readers that hang, a sleep. After
each it checks that the desktop, all magenta there, isn't in a picture of the screen and that the right password still
unlocks. `dev/lock/check.py` has the cases.

What it can't see: a flash between two pictures, and a desktop that shines through by less than about a fifth.

Never lock a nested session by hand instead: this runs in a container on top of the toolbox's files, with its own
systemd, logind, accounts and PAM and no network, so nothing in it can reach the real session. The sleep is a
stand-in. Pictures and logs are in `.dev-data/lock/`. Build the shell, the theme, the compositor and
gtklock first. Not in CI, which can't start such a container.

## Several screens

Wayfire's IPC adds a screen without a monitor to the running session, and takes
it away again, as plugging one in does. `dev/in-nested.sh grim FILE.png` shows
them all, `grim -o HEADLESS-1` only one. The new screen's name is in the reply:

```sh
dev/in-nested.sh python3 - <<'EOF'
import json, os, socket, struct
def call(method, **data):
    s = socket.socket(socket.AF_UNIX)
    s.connect(os.environ["WAYFIRE_SOCKET"])
    message = json.dumps({"method": method, "data": data}).encode()
    s.sendall(struct.pack("<I", len(message)) + message)
    with s.makefile("rb") as reply:
        return json.loads(reply.read(struct.unpack("<I", reply.read(4))[0]))
print(call("wayfire/create-headless-output", width=1920, height=1080))
# call("wayfire/destroy-headless-output", output="HEADLESS-1")
EOF
```

To take the session's own screen away too, add `[output:NAME]` with `mode = off`
to `.dev-config/wayfire.ini`, and remove it to get the screen back.
