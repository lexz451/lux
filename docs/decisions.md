# Decisions

Newest last. Each entry: date, decision, why, alternatives considered.

## 2026-12-20 · Build a shell on labwc, not a compositor

- **Why:** stacking (not tiling), a small C codebase we can realistically fork
  later, themeable server-side decorations, and support for layer-shell for
  panels and docks.
- **Alternatives:** our own compositor on Smithay or wlroots (full control, but
  months before a usable desktop); GNOME Shell extensions (run in the current
  session, but tied to GNOME's shell and release cycle).

## 2026-12-20 · GTK4 + gtk4-layer-shell for the shell UI

- **Why:** what we know about libadwaita and GTK CSS carries straight over,
  and the shell looks consistent with the apps users run.

## 2026-12-20 · Theme through libadwaita CSS variables, not a patched libadwaita

- **Why:** a user `gtk.css` loads at the highest priority and can override
  almost anything in the built-in stylesheet. A patched libadwaita has to be
  rebuilt on every update, distro updates overwrite it, and it never reaches
  Flatpak or Snap apps, which bring their own runtime.
- **Limits:** CSS changes looks only (colors, radius, spacing, header bar
  height, button styling), not layouts or behavior. `GTK_THEME` is a debug
  tool and breaks libadwaita, so don't use it.
- **Revisit if:** we hit something the CSS really can't reach.

## 2026-12-20 · Match the SSD theme to libadwaita's header bar

- **Why:** libadwaita apps always draw their own header bar (client-side
  decorations). labwc decorates Qt, GTK3 and Electron apps itself. Without a
  match, two title bar styles sit side by side.
- **How:** one palette drives both. Use the same height, colors and button
  shapes, and set the button layout once
  (`org.gnome.desktop.wm.preferences button-layout`).

## 2026-12-20 · Distro base: bootc image on Fedora Atomic

- **Why:** CI builds the OS image from a Containerfile. Users get atomic
  updates and rollback, and our own patches get baked into the image.
- **Alternatives:** Arch + archiso + own repo (native packages and newest GTK,
  but we run a repo and fix breakage); Fedora Workstation (stable native RPMs,
  but no atomic rollback by default).
- **Against:** Atomic is built around Flatpak apps.

## 2026-12-20 · Isolated dev workflow on the daily-driver machine

- **Why:** the host is a work machine. Builds go in Toolbx (`lux-dev`),
  iteration runs nested inside GNOME, real-session tests use a separate user
  (`luxdev`), and distro-level work happens only in a VM.

## 2026-12-20 · Naming

- **Decision:** codename Lux, app ID `io.github.lexz451.Lux`, binaries
  prefixed `lux-`.
- **Why:** an Arch-based LuxOS already ships a `lux` command. The codename can
  change cheaply until the first COPR package or image is published. After
  that, IDs, config paths and package names need migration code.

## 2026-12-20 · Theme generator in Python, standard library only

- **Decision:** `theme/generate.py` reads `theme/palette.toml` and writes the
  user `gtk.css`, the labwc themes and an `rc.xml` snippet. This does not pick
  the shell's language.
- **Why:** it's a build-time tool, so it needn't match the shell. Python ships
  on Fedora and in Toolbx, `tomllib` parses the palette, and the color math
  (flattening translucent colors for labwc) is easy. No new dependencies.
- **Alternatives:** POSIX shell + sed templates (color math gets brittle);
  waiting to write it in the shell's language (blocks theme work on that
  decision).
