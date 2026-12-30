# session

The session `.desktop` file for the login screen, the startup script, the
systemd user units and the Wayfire config.

- `lux-session`: starts Wayfire (`lib/lux-compositor`, a copy of
  `compositor/build/prefix`) with `~/.config/lux/wayfire.ini`, or Lux's own
  without one, and stops the units and clears the session's variables when
  Wayfire ends. It finds Lux's files from where it is itself: `~/.local` for
  `luxdev`, `/usr` on the image (`image/README.md`). The units and key bindings
  find programs through `PATH`. Wayfire's autostart runs `lux-session --ready`,
  which hands those variables to systemd and D-Bus, has the user's keyring opened
  (made at the first login, with the login password), then starts the units.
- `systemd/`: `lux-session.target` and a unit each for the panel
  (`lux-shell`), the dock (`lux-dock`), the notifications
  (`lux-notifications`) and Vicinae's server. See below.
  `lux-polkit` (`shell/README.md`) shows the password window when an app asks for
  admin rights; `lux-idle` and `lux-lock` are the lock screen's.
  `lux-bridge` applies the mouse, touchpad and keyboard settings, passes the
  accent color to apps and Vicinae, and keeps the screen on for apps that ask and while someone plays.
  `lux-weather` gets the weather for the panel. `lux-events` reads the calendars of
  Evolution Data Server for the notification pane; where that or the version it was
  built with is missing, its unit is skipped.
  `lux-tray` holds back the apps that open at login until the tray is up.
  `lux-welcome` shows a new user around, once. See below.
  `lux-ibus` runs IBus, only for who types with an input method. See below.
- `lux-lock`, `lock/`: the lock screen. See below.
- `wayfire.ini`: Wayfire's settings for a Lux session: plugins (including
  `lux-decoration` for title bars), four workspaces, `lux-session --ready` as
  autostart, Super+Space for Vicinae (the launcher) and
  Ctrl+Cmd+Enter for Ptyxis, the terminal. Wayfire's defaults
  cover the rest: Ctrl+Down the workspaces, Ctrl+Up all windows, Ctrl+Cmd+arrows to tile,
  Alt+Tab to switch windows. The login screen's picture stays until the
  desktop is drawn: `lux-curtain`, which `lux-session` sets up
  (`compositor/README.md`).
- `portals/`: which program answers the desktop portals' requests
  (`lux-portals.conf`), `lux-bridge` as the one for the accent color
  and the dark style (`lux.portal` and its D-Bus service file), and
  the screen sharing settings. See below.
- `sound/`: additions to PipeWire's and WirePlumber's settings: music at its own
  sample rate, a short buffer for musicians' programs, and the two choices of
  Settings > Sound. What they do is in `image/README.md`, why in
  `docs/decisions.md`. `install-dev.sh` puts them in luxdev's `~/.config`; they
  hold from the next login.
- `lux-mimeapps.list`: which app opens links, folders, PDFs and so on.
- `io.github.lexz451.Lux.Dev.desktop`: the "Lux (dev)" login session. It runs
  `/home/luxdev/.local/bin/lux-session`, so only the `luxdev` test user can
  start it.
- `install-dev.sh`: copies the current toolbox build of `lux-shell`, the
  generated styles, `lux-session`, the systemd units, the built Wayfire and `wayfire.ini`
  (with the generated `[lux-decoration]` section) and Vicinae's Lux theme
  and settings into `luxdev`'s home,
  and installs the session file. Rerun after every rebuild. See the root
  `CLAUDE.md`.

The host needs these Fedora packages at run time: `wlroots` and `yyjson`
(Wayfire links to both), `dbus-tools` (without it only a gray screen shows:
`lux-session` can't start the panel and the rest), `gtk4-layer-shell`,
`wayland-logout` and `ptyxis`.
The install command is in the root `CLAUDE.md`. The fonts are `vercel-geist-vf-fonts`,
`vercel-geist-serif-vf-fonts` and `vercel-geist-mono-vf-fonts`: without them `install-dev.sh` says so and
leaves the fonts as they are on Fedora. The lock screen needs `gtklock`
(which brings its PAM file, `/etc/pam.d/gtklock`), `adw-gtk3-theme` and
`swayidle`; without them the session runs, but can't lock. Run
`apps/build-gtklock.sh` before `install-dev.sh` for the newer gtklock the image has;
without it, or when it can't start, Fedora's locks the screen.

Run `apps/build-icons.sh` before `install-dev.sh` for the icons under the tiles
(`theme/README.md`, "Icons"); a MoreWaita you installed yourself is left alone. Then
`theme/build-symbols.sh`, for the symbols, folders and files: without it `install-dev.sh` stops and says so.

Screenshots and recordings need `grim`, `wl-clipboard` and `wf-recorder` too,
and editing them needs Satty: run `apps/build-satty.sh` before
`install-dev.sh`. The settings app is copied as it was last built for `luxdev`: run
`settings/build.sh --luxdev` again after a change to it.

| Keys | |
| --- | --- |
| Print or Super+Shift+5 | the capture toolbar |
| Ctrl+Print or Super+Shift+4 | screenshot of an area |
| Shift+Print or Super+Shift+3 | screenshot of the screen |
| Super+Ctrl+Escape | stop recording |
| Ctrl+Cmd+C (Super+A without Mac shortcuts) | the command center |
| Ctrl+Cmd+N (Super+N) | the notifications |

In the session: Ctrl+Cmd+Enter opens a terminal (Ptyxis), and Log
Out is in the command center's power menu. The power button asks before it turns the
computer off; pressed again, it does nothing. Ctrl+Alt+Backspace asks before it logs out;
pressed again a second later or more, it does so at once.
The apps are asked to close first: those with unsaved work show their own question.

Brave starts with GTK's colors and window buttons: `install-dev.sh` puts
`brave-preferences.json` in place as the start of a new profile, and leaves an
existing one alone (there: Settings > Appearance > Use GTK). The same file lets
Google's and Microsoft's sign-in pages open Settings again without asking
(`settings/README.md`, "Online accounts"), and closes a window with several tabs
without asking, so that logging out doesn't wait for it.

## Which Vicinae runs

`lux-vicinae.service` starts its server through `lux-vicinae`: Lux's own build, whose
symbols have no tiles, or the packaged one when that is missing or doesn't work
(`apps/README.md`).

## Vicinae's first window

Vicinae has a short setup of its own at a user's first login. New Lux users
don't see it: `lux-session` marks it as done
(`~/.local/state/vicinae/onboarding.json`) when that file isn't there yet, and
never changes one that is. The setup asks for what Lux has set already. The shortcut it
teaches is in Lux's own, `lux-welcome`.

There is one Lux theme, `lux`. An earlier Lux had `lux-light` and `lux-dark`:
`lux-session` removes those two files, and puts the new name in their place where
`~/.config/vicinae/settings.json` names them. Another theme someone chose stays.

## A new user's first login

`lux-welcome` (`shell/README.md`) opens once, for who never had a Lux session:

1. `lux-session` leaves a note, `~/.local/state/lux/first-start`, when there is no
   `~/.config/lux`. It makes that folder right after, so everyone who ever logged in has
   one, and an update never brings the window up. Neither does it come up for `luxdev`,
   where `install-dev.sh` puts files in that folder.
2. `lux-welcome.service` runs only where the note is.
3. The program takes the note away once its window is on the screen. When it fails before
   that, nothing else in the session notices, and the next login tries again.

"Welcome" in the launcher opens it at any time (`io.github.lexz451.Lux.Welcome.desktop`).

## Typing Chinese, Japanese and Korean

IBus does it, on the image (`image/packages`); without IBus installed a session just
has the keyboard layouts. Input methods are chosen in Settings > Keyboard and
switched as layouts are, with Super+Shift+Space or the panel's button.

- **Nothing runs without one.** When there is an input method in the list,
  `lux-bridge` loads two Wayfire plugins, `input-method-v1` and `lux-input-method`
  (`compositor/README.md`), and starts `lux-ibus.service`. They aren't in
  `wayfire.ini`, and mustn't be: with `input-method-v1` loaded, GTK 4 leaves accents typed
  with dead keys to the input method, and without IBus they'd be lost.
- **Taking the last one out of the list** leaves IBus running until the next login, for
  the same reason.
- **Letters** come from the keyboard layout, also while typing pinyin: a German one has
  Z and Y where they are on its keys. `lux-bridge` gives IBus the
  layout's own engine first and the input method after it, because IBus takes the letters
  from the last plain engine. A layout IBus has no engine for types pinyin with US letters.
- **Passwords:** the lock screen's never reaches IBus. In other password fields IBus
  passes the letters on as they are.
- **X11 programs** show the candidates at the bottom of their window, not at the text cursor.
  Some find IBus only by `XMODIFIERS` or `QT_IM_MODULES`, which `lux-session` sets
  when an input method is in the list: from the next login after choosing the first.
- `21_lux-ibus.gschema.override` has Lux's defaults for IBus's own settings. The fonts'
  are generated (`theme/README.md`).

```sh
systemctl --user status lux-ibus      # runs?
ibus engine                           # which one is on
```

## Crash recovery

The panel, the dock, the notifications and Vicinae's server are systemd user
units, so each one comes back a second after it crashes. After five starts within a minute it
stays down. A clean exit isn't a crash and also stays down.

```sh
systemctl --user status 'lux-*'          # what runs, what failed
journalctl --user -u lux-shell -b        # its output
systemctl --user reset-failed lux-shell  # after a crash loop, then:
systemctl --user start lux-shell
```

Apps opened from the dock or Vicinae each get a systemd scope of their own, so
nothing that happens to the program that opened them, or to another app,
takes them along:

```sh
systemctl --user list-units --type=scope 'app-lux-*' 'run-*'   # the dock's, Vicinae's
systemd-cgtop --user-unit=app.slice                            # what each one uses
```

**Adding a process:** copy `systemd/lux-dock.service` to
`systemd/lux-<name>.service`, change its description and `ExecStart=`, and add
its name to `Wants=` in `systemd/lux-session.target`. `install-dev.sh` installs
every file in `systemd/`, but the binary needs its own line there and in
`image/stage/lux-image-install`. The nested
session needs its own line too, in `dev/reload.sh`.

`lux-tiles` (app icons) isn't kept running: `lux-tiles.service` runs at login, and `lux-tiles.path` starts it when a
folder with menu entries changes. `systemctl --user start lux-tiles` does it by hand.

## Apps that open at login

Apps with a `.desktop` file in `~/.config/autostart` or `/etc/xdg/autostart`
(XDG autostart) open at login, once the panel's tray is up, and end with the
session. systemd makes a unit of each at login, so a new file counts from the
next one. An app that crashes stays closed. Nested sessions start none.

```sh
systemctl --user list-units --all 'app-*@autostart.service'
```

Apps ask for it themselves, Flatpak ones through the Background portal, or put
a copy of the app's `.desktop` file in `~/.config/autostart`. Settings > Startup
Apps turns them on and off, the standard way: a file with the same name in
`~/.config/autostart` that says `Hidden=true`, for the user's own as for those in
`/etc/xdg/autostart`. By hand, this is enough:

```ini
[Desktop Entry]
Type=Application
Hidden=true
```

The page leaves out what has `NoDisplay=true`, is kept off Lux by `OnlyShowIn=` or
`NotShowIn=`, or that systemd skips. `X-GNOME-Autostart-enabled=` does nothing:
systemd ignores it.

## Low battery

`lux-shell` warns at 20 percent and again, until closed, at 5, once each until
the battery charges. The levels are UPower's and hold for the whole computer:
`PercentageLow` and `PercentageCritical` in a file of your own in
`/etc/UPower/UPower.conf.d/` (its `README.md` explains the names).

At 2 percent (`PercentageAction`) UPower acts on its own, on any desktop. It saves the
memory to the disk (`HybridSleep`, or else `Hibernate`) and turns the computer off where
that isn't possible, as on a standard Fedora: what isn't saved is lost then. It doesn't
let the computer just sleep, unless told to (`/etc/UPower/UPower.conf` explains it).
`upower -d` shows what it will do, as `critical-action`.

## Lock screen

Ctrl+Cmd+Q, the command center's lock button and `loginctl lock-session` lock the screen.
It also locks when idle and always before the computer sleeps, which it does on the lock
screen at a press of the power button and, if you turn that on, by itself on battery.
While the screen is dark, a press only turns it on.
The locker is gtklock, in Lux's own build (`lux-gtklock`), styled by `theme/generate.py`,
always dark, with `lock/lock.ui` as its layout; `lux-lock` starts it and explains
its options.
It has the accent color and the wallpaper chosen in Settings. The picture is a
copy that `lux-shell` keeps, scaled down, in `~/.local/share/lux/lock/picture.jpg`,
so that the lock comes up at once whatever the original is. Without it, it's
Lux's own.

The text is always white, on a picture darkened for it. How much, in percent,
`lux-shell` measures when it makes the copy and writes to `veil` beside it
(`shell/src/veil.rs`). Locking never waits for that: without the file, or with
nonsense in it, it's 54%, enough for a white picture.

The fingerprint reader listens while the screen is locked, for who has a finger
enrolled, and a fingerprint under the field says so. The password works at the same time. After five
refused fingers only the password unlocks; gtklock doesn't count those after Enter on the empty field. In the dev session this needs
`sudo session/install-finger.sh`, since its PAM files aren't the image's; `--remove` puts that back. With several accounts each needs a finger of its own: Apple's reader
takes one that two accounts have for the first one's, and the other is refused.

Whatever is wrong with these files, there's a field to type the password in. A
broken style leaves GTK's look; when the layout can't be prepared, `lux-lock`
starts gtklock with its plain look at once.

`~/.config/lux/lock.ini`, in seconds, 0 for never. The defaults hold for
what is missing:

```ini
[lock]
# Without input for this long, the screen locks: on battery, and plugged in.
on-battery=300
on-mains=600
# A locked screen turns off after this long without input.
screen-off=30
# On battery, a locked computer goes to sleep after this long without input. Off by
# default: 900 is 15 minutes.
sleep-on-battery=0
```

Sleep on battery is off until a laptop was seen to wake from it (`docs/roadmap.md`). Without
it, a laptop left alone on battery runs until UPower turns it off ("Low battery").

Plugged in it never sleeps by itself. Unplugged after that time, it does within a
minute. It only sleeps once locked: with `on-battery=0`, only after you lock it. If it
wakes and nobody is there, it sleeps again after the same time.

The Lock Screen page in Settings writes this file. `lux-idle-reload.path`
restarts `lux-idle` whenever it changes, whoever wrote it.

Video players and web pages that ask for it hold the lock off, as does
`systemd-inhibit --what=idle`; `systemd-inhibit --list` shows who does. Apps ask
Wayfire, or `org.freedesktop.ScreenSaver` on D-Bus, which is `lux-bridge`. They also keep a locked screen
from going dark and the computer from sleeping, as does
`systemd-inhibit --what=sleep` for the sleep alone.

Playing with a gamepad or a guitar holds the lock off too, until a minute after the last move or note; then the whole
time counts again. After half a minute without mouse and keyboard, `lux-bridge` looks at gamepads, and at how loud it is where
a program already records from, such as AmpliTube (`shell/src/bridge/playing/`). It opens no microphone by itself and keeps no
sound. Steady hum doesn't count, nor does music from the speakers alone. A screen that's locked already stays locked. Singing or talking into a
microphone that a program records counts as well.

### The new lock screen

`lux-locker` (`shell/src/locker/`) is a lock screen of our own in GTK4, on trial. It looks like the
login screen and does what gtklock does here. To try it, add this under `[lock]` in
`~/.config/lux/lock.ini`; it holds from the next lock on:

```ini
new-lock-screen=1
```

`0`, or no such line, is gtklock. The Lock Screen page in Settings leaves the line alone.

- **If it crashes,** gtklock takes over, as below, until you unlock. The next lock tries it again.
- **If it hangs,** systemd ends it after 30 seconds without a sign of life, which is a crash like any other.
- **The password** is checked by a process of its own, with gtklock's PAM rules (`/etc/pam.d/gtklock`). A
  check that crashes is a failed try, and one that takes longer than 45 seconds is given up.
- **It refuses to start** outside `lux-lock.service`, but for the nested session it is started in, named with `--nested`.
- `journalctl --user -u lux-lock` has what it says, and which locker ran.

`dev/check-lock.sh` tries all this without a real screen (`dev/README.md`).

### When something is wrong

**If the screen readers' bus hangs,** the screen locks a second later than usual, without screen readers.
`journalctl --user -u lux-lock` says so.

**If the locker crashes** the screen stays locked and a new one comes up
within a second: gtklock with a plain look, without screen readers. Its button in the field shows what is typed. After a second crash it's Fedora's gtklock. If only Wayfire's crash picture stays,
press Ctrl+Cmd+Q. If that doesn't help, log in on a text console (Ctrl+Alt+F3)
as the same user and run `systemctl --user start lux-lock`; the last resort
is `loginctl terminate-session <id>`, which ends the session and its apps.
Never use `systemctl --user stop lux-lock` to unlock: it stays locked.
`loginctl unlock-session <id>` does unlock.

If the screen should ever stay dark, Ctrl+Cmd+Q turns it on. After a sleep it comes
on by itself.

Before a sleep, logind waits for the lock: 5 seconds at most, 10 on the image
(`image/files/usr/lib/systemd/logind.conf.d/50-lux.conf`). It takes under
a second, 0.2 of it so that the locked picture is on the screen before the computer
sleeps: the last picture before a sleep is the first one after it. That needs the
`lux-unlock` plugin too (`compositor/README.md`). A locker that crashes as it starts
gets about four seconds to come back. One that never starts doesn't stop the sleep: the
computer then sleeps unlocked, and `journalctl --user` says so.

To try the lock screen with a monitor that drops off and comes back, as many do
on waking, unplug and replug its cable while locked: the password field must
still be there and take what you type.

## What stays for the user's other desktops

- The style: `~/.config/gtk-4.0/gtk.css`, a link to Lux's `gtk.css`, holds for GTK 4
  apps everywhere. Lux adds it only where there is none; delete it to be rid of it.
  (`install-dev.sh` moves the copy an earlier Lux made to `gtk.css.before-link`. A
  file Lux didn't generate stays, and apps then don't get Lux's style.)
  With see-through windows, `lux-windows.css` beside it is a link to that style, and
  `lux-session` turns it back at the start and end of a session if `lux-bridge` couldn't.
- With see-through windows, the opacity of the terminal's profiles that were solid.
  `lux-bridge` takes it back at the end of the session; after a crash it stays until Lux
  has run again. `~/.local/state/lux/terminal.ini` has which ones they are.
- What Lux's settings app and command center change in GNOME's settings: accent
  color, mouse, keyboard. GNOME reads the same ones.
- `gtk-theme` is given back when the session ends. After a crash or a power cut
  Lux's stays, until the next Lux session has ended:
  `~/.local/state/lux/gtk-theme` has the original until then.
- Flatpak apps don't get `QT_QPA_PLATFORMTHEME`
  (`~/.local/share/flatpak/overrides/global`).
- Vicinae's settings, themes and its first window marked as seen, for who uses it
  there too.
- Sample rate and buffer size from Settings > Sound.

`~/.config/lux` and Lux's folders in `~/.local/share` and `~/.local/state` are read
by nothing else.

## Time format and animations

- `org.gnome.desktop.interface clock-format` (Settings > System > Date & Time)
  sets 12 or 24 hours for the top bar, the launcher and the lock screen. The lock
  screen and the login screen show only the numbers with 12 hours. Lux's default is 12 hours (`20_lux.gschema.override`).
  `install-dev.sh` gives `luxdev` its own copy of the schema for that: run it
  again after an update of `gsettings-desktop-schemas`.
- `org.gnome.desktop.interface color-scheme`: Lux has only a dark style and doesn't
  follow this. Its default is `prefer-dark`, for programs that read the setting
  themselves. A value someone chose, on another desktop too, is never changed:
  `lux-bridge` tells apps that ask the portal to be dark.
- `org.gnome.desktop.interface enable-animations` turns off Wayfire's
  animations too, not only those of apps.

## Mouse, touchpad and keyboard

`lux-bridge` passes GNOME's settings, which Lux's settings app writes, on to
Wayfire's `[input]` options, at login and on each change. They win over the
same options in `wayfire.ini`. All of these work with `gsettings` too; the ones
no page shows are marked with a star:

- `org.gnome.desktop.peripherals.mouse`: `left-handed`, `speed`,
  `accel-profile`, `natural-scroll`, `middle-click-emulation`*
- `org.gnome.desktop.peripherals.touchpad`: `speed`, `accel-profile`*,
  `natural-scroll`, `tap-to-click`, `tap-and-drag`*, `tap-and-drag-lock`*,
  `click-method`, `two-finger-scrolling-enabled`, `edge-scrolling-enabled`,
  `disable-while-typing`, `send-events` (only `disabled-on-external-mouse`)
- `org.gnome.desktop.peripherals.keyboard`: `delay`, `repeat-interval`,
  `repeat`
- `org.gnome.desktop.input-sources`: `sources`, `xkb-options`

One device can have settings of its own, by its name, in a section such as
`[input:Logitech MX Master 3]` of `wayfire.ini` (`install-dev.sh` overwrites
that file). It then follows only that section, the keyboard layout included.

**Shortcuts:** Settings > Keyboard > View and Customize Shortcuts writes the changed
ones to `~/.config/lux/shortcuts.ini`, which can be edited too:

```ini
[shortcuts]
# Wayfire's option, or command/NAME for a binding_NAME line in wayfire.ini.
expo/toggle = <super> KEY_W
# Several keys, and none.
command/capture = <super> <shift> KEY_5 | KEY_F9
command/terminal =
```

- Without a line, what `wayfire.ini` says holds. `lux-bridge` passes the file on to
  Wayfire, which keeps options it got that way: to change one of these in
  `wayfire.ini` afterwards, log in again.
- Only the keys come from this file, never a command. Lines with other names count
  for nothing, as do keys that can't be a shortcut: a letter without Ctrl, Alt or
  Super, the volume, brightness, media and power keys, and those that lock the
  screen, leave the session or switch to a text console.

**Several keyboard layouts:** Super+Shift+Space switches to the next one, on the
lock screen too, and so does a click on the panel's button, which shows the
active one and is only there with more than one. The key is
`always_binding_layout` in `wayfire.ini`. The first login takes the system's
layouts (`localectl`).

## The panel on a MacBook with a notch

With the strips next to the notch in use, the panel can be as high as they are, at any
resolution of that shape: "Match the Notch" under Appearance in Settings, which writes
`~/.config/lux/panel.ini`. The panel follows at once. Other screens keep the usual height.

```ini
[panel]
match-notch=true
```

## Displays

Every screen gets a scale that suits its size and resolution, at login and
when it's plugged in. Settings > Displays changes that, the resolution, the
places and more, and keeps it in `~/.config/lux/displays.ini`, which can be
edited too:

```ini
# A monitor, by maker, model and serial number, wherever it's plugged in.
[Dell Inc. DELL U2720Q ABC123]
scale = 1.5

# Or whatever is plugged in there.
[HDMI-A-1]
scale = 1.6667
mode = 3840x2160@59.997
position = 2560,0
transform = 180
off = false
```

- Applies as soon as the file is saved. Without a line, that setting is automatic
  again. `install-dev.sh` leaves the file alone.
- From 0.5 to 4. Sharpest are the scales that divide the resolution into whole
  numbers; on 3840x2160: 1, 1.25, 1.3333, 1.5, 1.6667, 2, 2.5 and 3.
- `position` is the top left corner, in pixels after scaling. Places that overlap
  or leave a gap count for nothing: the screens are then side by side.
  `transform` is `normal`, `90`, `180` or `270`, or one of them flipped: `flipped`,
  `90_flipped` and so on.
- `mirror = eDP-1` shows the picture of another screen, by its connector or its
  monitor's name; `mirror = none` is its own. Only `off` and `mode` count beside it.
  While the other one is unplugged, off, under a closed lid or turned, the screen has
  its own picture.
- One screen always stays on. One with `off = true` comes back when the last
  other one is unplugged or its lid closes.
- A monitor's name is what Settings writes there when something is changed. A part
  the monitor doesn't tell is `Unknown`. The file has serial numbers in it, so
  Settings makes it readable for its user only.
- The same lines in an `[output:HDMI-A-1]` section of `wayfire.ini` hold too, but
  `install-dev.sh` overwrites that file. `displays.ini` goes first.

X11 apps (Xwayland) have the right size but look soft at a scale other than 1:
they're drawn at 1 and enlarged. Wayfire can leave the scaling to them
(`force_xwayland_scaling` in `[workarounds]`), which is sharp, but then apps
that don't scale themselves are tiny.

## Portals

Browsers and Flatpak apps open files, share the screen, take screenshots and
read the dark style through `xdg-desktop-portal`. D-Bus starts it on
the first request, and it ends with the session.

Every libadwaita app, Lux's own included, takes the accent color from there and
nowhere else. `lux-bridge` answers for it, as the GTK backend doesn't have it.
To see what apps get:

```sh
gdbus call --session -d org.freedesktop.portal.Desktop -o /org/freedesktop/portal/desktop \
  -m org.freedesktop.portal.Settings.ReadOne org.freedesktop.appearance accent-color
```

They need `xdg-desktop-portal`, `xdg-desktop-portal-gtk` and
`xdg-desktop-portal-wlr`; `xdg-desktop-portal-gnome` and `nautilus` for the
Files picker (without the GNOME backend it's a GTK3 one); and
`adw-gtk3-theme` for the GTK3 dialogs.

Options, for a settings page later:

- `~/.config/xdg-desktop-portal-wlr/Lux`: `max_fps`, the frame limit when
  sharing the screen. `install-dev.sh` overwrites it.
- `~/.config/mimeapps.list`: the user's default apps, as every desktop keeps
  them.
- `flatpak permission-show`, `flatpak permission-reset`: what apps were
  allowed, such as screenshots.

```sh
systemctl --user status 'xdg-desktop-portal*'
journalctl --user -u xdg-desktop-portal -b
```
