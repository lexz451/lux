# shell

Panel, OSD, notifications, dock and screen capture (GTK4 + gtk4-layer-shell), in Rust. The
launcher is Vicinae, a separate app (`docs/decisions.md`).

`lux-shell` is a top bar on every screen: a layer-shell surface anchored to the
top edge that reserves its space, over a desktop background
(`src/background.rs`: the wallpaper in `assets/`, built into the binary, on the
background layer). The bar is a `GtkCenterBox` with class `lux-bar`:

- start:
  - the Apps button, which runs `vicinae toggle`, as Super+Space does
    (`session/wayfire.ini`).
  - what's playing (`src/media/`), through MPRIS, while something does and for ten minutes
    paused. A click opens its pane, a middle click plays or pauses, the wheel changes the
    volume.
- end:
  - tray icons from apps (`src/tray/`): a StatusNotifierItem host, with
    the watcher too when the session has none, and dbusmenu menus. Those without room
    go behind an arrow (`src/tray/area.rs`, `src/fit.rs`).
  - the weather (`src/weather_pane.rs`), which opens a pane.
  - the system status button: network (`src/network.rs`) and battery
    (`src/battery.rs`) icons, when they have something to say, and one that is always
    there. A right click has a menu for power, a click opens the command center
    (`src/command_center/`): buttons for a screenshot, the settings,
    locking and power, each only there when its program is; volume, with an
    arrow to choose the output when there are several (`src/audio/outputs.rs`,
    needs `pw-dump`), screen and keyboard brightness; and tiles for Wi-Fi, Bluetooth, power mode,
    airplane mode and do not disturb (a switch of `lux-notifications`);
    and a card for what's playing while the bar doesn't have it (`src/command_center/media.rs`).
    `lux-shell command-center` and `lux-shell notifications`, which the shortcuts run, open and close
    these two panes on the screen in use (`src/remote.rs`).
    The power page (`src/power.rs`) has
    Sleep, Restart and Power Off through systemd-logind and Log Out
    through `wayland-logout`. When a program blocks one (an inhibitor), its
    row says so, and choosing it shows who and why and asks. All but Sleep have the
    apps close first, and wait for them (`src/closing.rs`). The power button
    (`src/power_key.rs`), Ctrl+Alt+Backspace (`lux-shell leave`) and the launcher
    (`lux-shell log-out`, `restart` and `power-off`) open the same questions.
    Sleep, Restart and Power Off only act when `LUX_SESSION=1`, which
    `session/lux-session` sets; nested they only print what they would do.
  - the clock (`src/clock.rs`), a button that opens the notification pane.
    `src/notifications.rs` reaches `lux-notifications` for it.

The bar is transparent over the background, with black or white text by how
bright the picture is behind it (`src/legible.rs`, which measures with
`src/luminance.rs`). It turns into a surface like the panes
(solid `#171717` without the brightness limit below) where neither can be read, with high contrast, and while a window on its
screen reaches under it (`src/wayfire.rs` follows where windows are). A maximized window ends below it and
doesn't change it. It is 30px tall. Its styles and the
command center's are in `src/style.rs`, the shell's
own CSS. The app ID lives in `APP_ID` in `src/lib.rs`. Run `cargo test` for
the unit tests, and `cargo run --example tray-test` for a test tray icon (see
`dev/README.md`).

The command center, the panes of the weather and the music (all `src/side_pane.rs`) and the
notification pane (`src/notifications/window.rs`) behave the same: Escape or a click anywhere else closes
them, opening one closes the others, and each opens once off the screen after the program
starts, so that the first opening is smooth. They share their look with the banners, the
OSD and Lux's dialogs (`src/dialog.rs`): `src/surface.rs` has every color, size
and shape, and Wayfire blurs what's behind (`[blur]` in `session/wayfire.ini`).
There is only a dark style, whatever GNOME's `color-scheme` says. The surfaces are at 70%
while Lux's `lux-glass` plugin says that it limits how bright the blur gets, else, and with
high contrast, at 92% (`follow_glass`). What's drawn on an accent color is dark
(`--lux-on-accent`).
`src/menus.rs` closes the bar's menus for Escape and clicks on the wallpaper.

## Several screens

- `src/monitors.rs` opens a background and a panel (`src/panel.rs`), and a dock
  (`src/dock/view.rs`), for each screen, and closes them when it goes.
  They have to be closed: gtk4-layer-shell would move them to another screen.
- What they show is there once, whatever the number of screens: the tray, the
  network, the battery, a recording and the panes' state (`Services` in
  `src/panel.rs`, handed to each panel's widgets by `src/shared.rs`), and the
  dock's windows, badges, settings and drags (`src/dock/model.rs`).
- There is one of each pane. They open on the
  screen whose panel was clicked, move there from another one, and close when
  their screen goes. The panel passes the screen's name to
  `lux-notifications` with the `pane` action.
- The OSD, banners and dialogs name no screen, so Wayfire shows them on the one
  in use, and gtk4-layer-shell moves them when it goes.
- With no screen left, Wayfire stands in with one called `NOOP-1`, which gets
  its panel like any other. The programs also go on without any window.

`dev/README.md` tells how to try it without more monitors.

## lux-dock

The dock (`src/dock/`) is a second program in this crate, with its own
process. What the programs share is in `src/lib.rs`: the open windows
(`toplevels.rs`) and Wayfire's IPC (`wayfire.rs`).

- Pinned apps, then the other running ones, with a dot under each
  running one. Click:
  start, focus, minimize, or go to the app's next window. Middle click or
  Ctrl+click: new window. Scroll: through its windows. Right click: its
  windows, its own actions, pinning, and the dock's settings.
- Drag an app to move or pin it, or off the dock to unpin it. Drop files on
  an app to open them, or a desktop file on the dock to pin it.
- Rest on an app to see its windows (`previews.rs`), also minimized ones and those of
  other workspaces. Click one to go to it, or close it with its button. The pictures
  (`picture.rs`) need Lux's `lux-capture` plugin and Wayfire's `ext-toplevel`: without
  them, the app's icon stands in.
- The trash is at its end (`trash.rs`), for the trash of every drive. Click: open it
  in Files. Its menu empties it, after Files has asked, and files dropped on it go
  there. It needs GVfs: without it, as in the toolbox, the dock has no trash.
- Ctrl+Cmd+1 to 9 (Super+1 to 9 without Mac shortcuts) run `lux-dock activate <n>`, as if the nth app was clicked.
- Every screen has one, with the same apps and all windows. Dragging an app from
  one to another moves it as within one, and each hides for its own windows.
- It looks like macOS's: compact, floating off the bottom edge. Its surface is the
  shared one of `src/surface.rs`.
- Badges, progress bars and attention come from the LauncherEntry D-Bus
  signal (`badges.rs`), which browsers and chat apps send.
- It stays on screen and windows stop above it. Its menu can make it slide
  away for windows or always (the bottom edge brings it back), change its
  size, turn on magnification, and hide the previews and the trash. The settings are in
  `~/.config/lux/dock.ini`: `pinned`, `hide` (`never`, `dodge`, `always`), `icon-size`,
  `magnify`, `previews`, `trash`.

## lux-notifications

The notification server (`src/notifications/`), a third program with its own
process. It owns `org.freedesktop.Notifications` (`server.rs`).

- Banners (`banners.rs`) slide in under the panel's right end, up to four. A
  click runs the default action, or opens the app. The close button and the
  actions show under the pointer, which also stops the clock; dragging one to
  the right dismisses it. They go after 5 seconds or the app's own time;
  critical ones stay.
- The pane (`pane.rs`) opens from the date: notifications by app, newest
  first, several of one app as a stack that its arrow opens, and a calendar
  (`calendar.rs`) with only the weeks of the month.
  Escape, a click outside or between the cards, or the date closes it. Up and
  Down go through the cards, Enter runs one, Delete closes it.
- Banners and the pane are one list (`rows.rs`) in one window (`window.rs`),
  which grows down to the bottom of the screen as the pane opens. So a banner
  that shows stays where it is and is the pane's top card. A second, empty window
  catches the clicks beside it.
- At most 100 are kept (`store.rs`); an app that sends more only
  pushes out its own. When an app's own time limit runs out the app is told
  (reason 1) and the notification stays in the pane without its actions.
- They're still there after a crash and at the next login (`history.rs`), from
  `~/.local/state/lux/notifications.json`, which only the user can read. Not
  stored: transient ones, and pictures. Actions stay only while the program that
  sent it is on the bus. No file when there are no notifications.

- A sound only when the app asks for one (`sound.rs`), from the freedesktop sound
  theme or a file, through `pw-play`. None in Do Not Disturb or with GNOME's
  `event-sounds` off, one at a time, five seconds at most.

- An app that offers `inline-reply`, as KDE's server names it, gets a Reply
  button (`reply.rs`). It opens a field in the buttons' place: Enter sends, Escape
  goes back. The banners have the keyboard only while it's open. What is typed
  stays through changes of the card, in memory only.
- Everything from apps is checked: `markup.rs` keeps bold, italic and
  underline, `image.rs` bounds pictures, and hints of the wrong type are
  ignored.
- The panel uses its two GApplication actions, `pane` (with the name of the
  screen, or an empty one to close it) and `do-not-disturb`. The second is GNOME's `show-banners` setting in a real session, and only
  kept in memory in a nested one.
- Its look is the shared one of `src/surface.rs`.

## lux-welcome

The window a new user sees once (`src/welcome/`), a libadwaita app in a process of its own
that ends with it. When it opens is in `session/README.md`.

- **Keyboard:** what copies, pastes and quits, and the switch for shortcuts as on a Mac. It
  writes `keyboard.ini` through `keyboard_config.rs`, as the Shortcuts page in Settings does.
- **Launcher:** its keys, to try. The page hears from Wayfire that the launcher's window
  opened (`wayfire::watch_opened`), whatever opened it.
- **End:** the accent colors, which set GNOME's `accent-color` as the Appearance page does,
  and rows that open Settings (`src/settings_app.rs`), one for Wi-Fi only where there is the
  hardware and no connection.
- The keys are the ones on the user's keyboard (`welcome/keys.rs`): Cmd on Apple's, and on
  others Alt, or Super with the Mac shortcuts off. With both kinds connected, Apple's
  count, as in Settings. Shortcuts the user changed show as they are now.

To see it nested: `dev/in-nested.sh shell/target/debug/lux-welcome`.

## lux-tiles

Makes the icon theme with every app's icon on a tile (`src/tiles/`; the rule is in
`theme/README.md`, "Icons"). It draws what is new, takes away what is gone and ends:
systemd runs it at login and when menu entries change (`session/systemd/lux-tiles.*`). About 0.8 s for
70 apps the first time, 0.05 s when nothing changed.

- `find.rs` picks the file for each menu entry, `measure.rs` looks at the icon, `draw.rs` is the rule,
  `update.rs` keeps the folder. `sources` in the theme's folder has the hash of each icon:
  the same hash isn't drawn again, nor is a file that gave no tile.
- **Icon files come from any package**, so each is read in a process of its own (`lux-tiles draw`, `picture.rs`):
  its input and output are pipes, it can open no files or connections, and it has 1 GB of memory and 5 seconds of
  the processor. If it fails, the app keeps its icon.
- Outside a session of Lux's it does nothing, and nested it writes only to that session's own folder.
- **Programs find a tile** by the icon's name, through GTK. An icon given as a file (Slack, Docker Desktop, AmpliTube) and one that also stands for
  something else (a printer) has its tile under another name, which `icons::tiled` finds
  (`src/icons.rs`). `icons::follow` reads the theme again when `sources` changes: GTK by itself notices only
  late. The dock, Cmd+Tab (through the dock), notifications and what's playing (`src/media/`) do both.
- `symbols.rs` is another job of the same program: `lux-tiles symbols` makes the theme's symbols when Lux is built
  (`theme/build-symbols.sh`), and `files.rs` its folders, files and devices. It never runs on the user's computer.
- **Folders follow the accent color:** `icons::set_accent` turns a link, here at login and in `lux-bridge` (`accent.rs`) after a
  change, which then has open programs read the theme again (`theme/README.md`, "Folders and files").
- **Not yet:** the launcher and Settings show tiles by name, but an app's icon given as a file stays plain there.

## lux-weather

The weather for the panel, beside the date, and for the five days under the calendar, in
a process of its own. It asks nothing until `~/.config/lux/weather.ini` has a city
(`src/weather_config.rs`), and never looks for the place itself.

- Data comes through libgweather (`weather/source.rs`): the nearest airport for now, the
  US weather service or MET Norway for the days ahead. Requests carry Lux's app ID, its
  GitHub page as the contact, and the place in at most four decimals; for a city of
  libgweather's list that is its airport. Every 30 minutes, 5 after a failure.
- The panel and the pane read the state of its GApplication action `weather`
  (`src/weather.rs`). Killed, offline for three hours or without a city, both parts are gone.
- A day's symbol is the worst weather that lasts for a third of its daylight
  (`weather/days.rs`).
- `Search` on D-Bus finds cities for the settings, in libgweather's list on the computer.
- The tile's tooltip names the source, which MET Norway's license asks for.

## lux-events

The events under the calendar, read only, from Evolution Data Server, in a process of its
own that can't start where its library `libecal` is missing. The image has
it; without it the pane is as it was, without a word about events.

- It starts Evolution Data Server when the pane is opened for the first time, not at
  login. That then runs until the session ends.
- libecal works out events that repeat, with exceptions, moved days and time zones. All
  the calls to it, declared by hand, are in `events/eds.rs`. Cancelled events are left out.
- On D-Bus it has `List` and the signal `Changed` (`src/events.rs`). It answers one
  question after the other and waits for each calendar.
- `notifications/events.rs` shows them: a dot on days with events, the chosen day's list,
  one open at a time. "Open in Calendar" starts the app that opens calendar files, on
  whatever day that shows, and is only there with such an app.

## lux-agents

The open sessions of Claude Code, for the face in the top bar and its pane (`agents_pane/`), in a
process of its own. It only reads, and asks nothing of the internet.

- Claude Code keeps a file for each session, `sessions/PID.json` in its settings folder: `~/.claude`, or one
  for each account in Orca (`agents/claude.rs`). **Nobody promises what is in it.** A file that doesn't look as
  expected is left out, so after a change there the face is gone rather than wrong.
- A session counts while its process runs, told by when that started: a crash leaves the file behind.
  Its end comes from the kernel (`agents/process.rs`), so nothing is looked at again and again.
- "Needs you" is for the status `waiting`. That Claude Code writes it for permissions isn't confirmed yet.
- A click on a session goes to the window of the program it was started from, and in Orca to its tab
  (`agents/terminal.rs`), nested only to windows in there. With several tabs in one window, only the window.
- `LUX_AGENTS_FOLDERS` names other folders, for tests.

## See-through app windows

Off unless `~/.config/lux/windows.ini` has `see-through=true` under `[windows]`
(`src/windows_config.rs`). `lux-bridge` (`src/bridge/windows.rs`) then has the
`lux-glass` plugin blur what's behind app windows, and once that says it does, turns the
link `~/.config/gtk-4.0/lux-windows.css` from an empty file to `gtk-see-through.css`. Lux's
`gtk.css` imports it at its end; a `gtk.css` of the user's own doesn't, and the windows stay
solid. The link names the empty file again when the session ends, for the user's other
desktops; after a crash of the whole computer it stays as it was until Lux has run again.

**Open apps change at once.** GTK reads `gtk.css` when an app starts and keeps it, but it goes
through it again when a setting changes that media queries ask for, and then loads what it
imports from disk again. So after turning the link `lux-bridge`, which is a backend of the
settings portal, announces `reduced-motion` as changed and as what it was, right after each
other (`accent.rs`). Nothing is stored. It isn't done at login, and an app without that portal
changes when it's started again. Check it at each release of GTK (`gtkcssprovider.c`,
`maybe_rerender_style_sheet`).

**The terminal** (`src/bridge/terminal.rs`) paints its own background and has a setting for it in
each profile. Lux sets 70% where the user had 100%, and takes it back with the switch and at
the end of the session. A profile the user changes meanwhile is theirs.

## lux-polkit

The password window (`src/polkit/`), polkit's agent for the session. Only in a real
Lux session: nested, it would take the requests of the host's.

- polkit says what for and who may answer. Its own helper checks the password with
  PAM (`helper.rs`); this never decides anything. PAM may ask more than once.
- One request has the window, the others wait. Each is cancelled on its own, and goes
  when its program withdraws it. Only polkit itself can ask or withdraw.
- The message comes from polkit's files, but may hold words of the program that asks:
  it's plain text, without line breaks, and cut. Details names that program by its file, from the
  process polkit names, and the action.
- The window is an overlay with the keyboard to itself. The lock screen is over it
  and takes the keys; afterwards it's still there.
- The password goes from GTK's protected memory to the helper's input, and is
  overwritten. It's in no argument and no log.

## lux-locker

The new lock screen, on trial (`src/locker/`, `session/README.md`, "The new lock screen"). It shares its look with
the login screen (`src/account_view.rs`, `src/backdrop.rs`) and the talk with PAM (`src/conversation.rs`).

- The compositor holds the lock (`ext-session-lock`, through the `gtk4-session-lock` crate), so a crash
  leaves the screen locked. The program ends with success only after unlocking.
- `lux-locker check-password` is the process that asks PAM. Only its own word over a pipe that no
  PAM module knows of unlocks, never how it ended. A second one waits for a finger meanwhile.
- Every screen has the whole lock screen, with one text for all of them.
- It opens no menus and tooltips: a lock screen can have no other windows.
- It uses neither the session's bus nor the portal nor an input method, so that none of them can hold it up.
- What was typed is kept in `secret.rs`'s `Secret`, which wipes it, and no other program may look into the
  process. GTK and PAM keep copies of their own for a moment.

## lux-capture

Screenshots and recordings (`src/capture/`), a fourth program. It isn't kept
running: a key starts it, and it ends once there's nothing left to show.

- `lux-capture` opens the toolbar, or closes it: an area, a window or the
  screen, as a screenshot or a recording. Dragging or clicking captures at
  once; Escape closes it. `area` goes straight to dragging one, `screen` takes
  the focused screen, `stop` ends a recording. The keys are in
  `session/wayfire.ini`.
- A screenshot (`shot.rs`: grim, or the `lux-capture` plugin for a window) is
  saved and copied. `thumbnail.rs` shows it at the bottom right: click to edit
  it in Satty, drag it into an app, or leave it. An edit is saved beside the
  original, with "(edited)" in its name, and is then the one shown and copied. Satty
  comes from `apps/build-satty.sh`; without it the picture opens in the default viewer.
- A recording (`recorder.rs`) is wf-recorder's, VP9 in WebM. The panel shows
  its time and stops it (`src/recording.rs`), through the GApplication action
  `recording`, which goes away with the process. If wf-recorder dies the
  panel's button goes and a notification says so; if `lux-capture` dies,
  wf-recorder finishes the file and stops.
- A window's recording follows it, without what covers it (`stream.rs`), through
  GStreamer instead of wf-recorder and with the same endings. Closing the window
  ends it. The video keeps the size the window had: it's scaled down if it grows,
  with black around it if it shrinks. Its menus and dialogs aren't in it. Without
  GStreamer's plugins, what's recorded is the place the window was in.
- With several screens, each capture is of one of them.
- `lux-capture source` asks in Vicinae which screen or window to share, for the
  portal (`source.rs`), and exits.
- Settings, in `~/.config/lux/capture.ini` under `[capture]`. The Screen
  Capture page in Settings has all but `sound`:

  | Key | Default | |
  | --- | --- | --- |
  | `screenshot-folder` | `Screenshots` in Pictures | |
  | `recording-folder` | `Screencasts` in Videos | |
  | `thumbnail-seconds` | `6` | up to 60; 0 for no thumbnail |
  | `pointer` | `false` | the pointer in screenshots; recordings always have it |
  | `window-shadow` | `true` | a window's shadow in its screenshot |
  | `frame-rate` | `30` | of recordings, 5 to 120 |
  | `sound` | `off` | `computer` or `microphone`; the toolbar's choice is kept here |

## All of them

D-Bus goes through GIO (`src/dbus.rs`). Crates are listed in `Cargo.toml`
and recorded in `docs/decisions.md`. Built with plain Cargo; see the root
`CLAUDE.md` for the toolbox build and the nested session.
