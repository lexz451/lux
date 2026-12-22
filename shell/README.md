# shell

Panel, OSD and notifications (GTK4 + gtk4-layer-shell), in Rust. The
launcher is Vicinae, a separate app (`docs/decisions.md`).

`lux-shell` is a top bar: a layer-shell surface anchored to the top edge that
reserves its space, over a desktop background (`src/background.rs`: the
wallpaper in `assets/`, built into the binary, on the background layer). The bar is a
`GtkCenterBox` with class `lux-bar`:

- start: the Apps button, which runs `vicinae toggle`, as Super+Space does
  (`session/wayfire.ini`).
- end:
  - tray icons from apps (`src/tray/`): a StatusNotifierItem host, with
    the watcher too when the session has none, and dbusmenu menus.
  - the system status button: network (`src/network.rs`) and battery
    (`src/battery.rs`) icons, which open the command center
    (`src/command_center/`): power actions, volume, screen and keyboard
    brightness, and tiles for Wi-Fi, Bluetooth, power mode, dark style,
    airplane mode and do not disturb. The power menu (`src/power.rs`) has
    Suspend, Restart and Power Off through systemd-logind and Log Out
    through `wayland-logout`. Power actions and do not disturb
    only act when `LUX_SESSION=1`, which `session/lux-session` sets; nested
    they only print what they would do. Dark style also acts when
    `LUX_NESTED=1`, which `dev/nested.sh` sets: that session has its own
    settings. Run any other way, it only prints too.
  - the clock (`src/clock.rs`).

The bar is transparent over the background with white text, and turns solid
(header bar colors) while a window is maximized or fullscreen:
`src/toplevels.rs` follows window states through
wlr-foreign-toplevel-management. It is 26px tall. Its styles and the
command center's are in `src/style.rs`, the shell's
own CSS. The app ID lives in `APP_ID` in `src/lib.rs`. Run `cargo test` for
the unit tests, and `cargo run --example tray-test` for a test tray icon (see
`dev/README.md`).

## lux-dock

The dock (`src/dock/`) is a second program in this crate, with its own
process. What the two share is in `src/lib.rs`: the open windows
(`toplevels.rs`) and Wayfire's IPC (`wayfire.rs`).

- Pinned apps, then the other running ones, with a dot under each
  running one. Click:
  start, focus, minimize, or go to the app's next window. Middle click or
  Ctrl+click: new window. Scroll: through its windows. Right click: its
  windows, its own actions, pinning, and the dock's settings.
- Drag an app to move or pin it, or off the dock to unpin it. Drop files on
  an app to open them, or a desktop file on the dock to pin it.
- Super+1 to 9 run `lux-dock activate <n>`, as if the nth app was clicked.
- It looks like macOS's: compact, floating off the bottom edge, and of glass,
  which Wayfire blurs (`[blur]` in `session/wayfire.ini`).
- Badges, progress bars and attention come from the LauncherEntry D-Bus
  signal (`badges.rs`), which browsers and chat apps send.
- It stays on screen and windows stop above it. Its menu can make it slide
  away for windows or always (the bottom edge brings it back), change its
  size, and turn on magnification. The settings are in `~/.config/lux/dock.ini`:
  `pinned`, `hide` (`never`, `dodge`, `always`), `icon-size`, `magnify`.

## Both

D-Bus goes through GIO (`src/dbus.rs`). Crates are listed in `Cargo.toml`
and recorded in `docs/decisions.md`. Built with plain Cargo; see the root
`CLAUDE.md` for the toolbox build and the nested session.
