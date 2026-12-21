# shell

Panel, launcher, OSD and notifications (GTK4 + gtk4-layer-shell), in Rust.

`lux-shell` is a top bar: a layer-shell surface anchored to the top edge that
reserves its space, over a desktop background (`src/background.rs`: a
gradient from the accent color on the background layer). The bar is a
`GtkCenterBox` with class `lux-bar`:

- start: the Apps button, which opens the launcher (`src/launcher.rs`): a
  centered search over installed apps, also opened by Super through the
  `app.launcher` action.
- end:
  - tray icons from apps (`src/tray/`): a StatusNotifierItem host, with
    the watcher too when the session has none, and dbusmenu menus.
  - the system status button: network (`src/network.rs`) and battery
    (`src/battery.rs`) icons, which open the command center
    (`src/command_center/`): power actions, volume, screen and keyboard
    brightness, and tiles for Wi-Fi, Bluetooth, power mode, dark style,
    airplane mode and do not disturb. The power menu (`src/power.rs`) has
    Suspend, Restart and Power Off through systemd-logind and Log Out
    through `wayland-logout`. Power actions, dark style and do not disturb
    only act when `LUX_SESSION=1`, which `session/lux-session` sets; nested
    they only print what they would do.
  - the clock (`src/clock.rs`).

The bar is transparent over the background with white text, and turns solid
(header bar colors) while a window is maximized or fullscreen:
`src/toplevels.rs` follows window states through
wlr-foreign-toplevel-management. It is 26px tall. Its styles, the background
gradient and the command center's styles are in `src/style.rs`, the shell's
own CSS. The app ID lives in `APP_ID` in `src/main.rs`. Run `cargo test` for
the unit tests, and `cargo run --example tray-test` for a test tray icon (see
`dev/README.md`).

D-Bus goes through GIO (`src/dbus.rs`). Crates are listed in `Cargo.toml`
and recorded in `docs/decisions.md`. Built with plain Cargo; see the root
`CLAUDE.md` for the toolbox build and the nested session.
