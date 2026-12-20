# shell

Panel, launcher, OSD and notifications (GTK4 + gtk4-layer-shell), in Rust.

Right now `lux-shell` is an empty top bar: a layer-shell surface anchored to
the top edge that reserves its space. The app ID lives in `APP_ID` in
`src/main.rs`.

Crates (each approved, ask before adding more): `gtk4`, `libadwaita`,
`gtk4-layer-shell`. Built with plain Cargo; see the root `CLAUDE.md` for the
toolbox build and nested run commands.
