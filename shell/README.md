# shell

Panel, launcher, OSD and notifications (GTK4 + gtk4-layer-shell), in Rust.

Right now `lux-shell` is a top bar: a layer-shell surface anchored to the top
edge that reserves its space, over a desktop background (`src/background.rs`:
a gradient from the accent color on labwc's background layer, which lets
clicks through to labwc's desktop menu). The bar is a `GtkCenterBox`:

- center: clock ("Sun Dec 20 15:42", 24-hour), `src/clock.rs`
- end: network (`src/network.rs`, NetworkManager's primary connection) and
  battery (`src/battery.rs`, UPower's display device, hidden without a
  battery). Both read the system bus through `gio::DBusProxy`
  (`src/dbus.rs`), and their icons follow GNOME's top bar. Then the power
  menu (`src/power.rs`): Suspend, Restart and Power Off through
  systemd-logind, enabled only when logind answers "yes" (no polkit agent
  yet), and Log Out through `labwc --exit`. The logind actions only run when
  `LUX_SESSION=1`, which `session/lux-session` sets; nested runs share the
  host's system bus, so there they only print what they would do.

The bar is transparent over the background with white text, and turns solid
(header bar colors) while a window is maximized or fullscreen:
`src/toplevels.rs` follows window states through
wlr-foreign-toplevel-management. It is 26px tall. Its height and styles, the
background gradient and a compact style for panel buttons are in
`src/style.rs`, the shell's own CSS. The app ID lives in `APP_ID` in
`src/main.rs`. Run `cargo test` for the icon choice tests.

Crates (each approved, ask before adding more): `gtk4`, `libadwaita`,
`gtk4-layer-shell`, `wayland-client` and `wayland-protocols-wlr` (window states
from labwc, `src/toplevels.rs`). Built with plain Cargo; see the root
`CLAUDE.md` for the toolbox build and nested run commands.
