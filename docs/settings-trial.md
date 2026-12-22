# Trial: a patched GNOME Settings

2026-12-22. The question from `decisions.md`: are the patches worth carrying?
How to build it and the list of every option are in `settings/README.md`.

**Recommendation: continue**, which Alex decided the same day. The patches are small and most of the app comes
finished. The work is in what the pages need from the rest of Lux, and an app
of our own would need that too.

## What it takes

| | |
| --- | --- |
| GNOME's files changed | 16, with 86 lines added and 58 removed |
| Files added to GNOME's source | 2, 143 lines, mostly the list of what is hidden |
| Lux's own Rust (`settings/pages`) | 237 lines, of which the Dock page is 172 |
| Full build, 24 cores | about 40 seconds |
| Program | 3.6 MB; GNOME's own, stripped, is 4.1 MB |
| Installed | 24 MB, mostly translations |
| Build packages | about 500, in a toolbox of their own |

## The next release

The patches for 51.2.1, tried on other versions, with no fuzz allowed:

- **51.0:** all three apply.
- **Main (52 alpha, 636312669359, 2026-12-18):** at first two spots failed,
  the list of pages to build and the list of build options, because main had
  added lines there. Both patches now touch a steadier spot, and all three
  apply. That is hindsight, so expect a spot or two like this per release.
  Every hidden option still exists there.
- **Main doesn't fully build here:** it wants GLib 2.91, newer than Fedora
  45's. With that check removed, everything compiled except one file of GNOME's
  that uses the new GLib. So the patched app was never linked or run on main.
- **50.5, going back:** ten files fail. GNOME 51 reformatted its whole source.
  A release that does this again means redoing most of the patches by hand.

What no patch check finds is a new option that does nothing on Lux. Someone
has to read the changes to the pages we keep, twice a year.

## Rust pages in the C app

Yes, cleanly. `settings/pages` is a static library with one C function per
page, which returns the page's type. The page is a subclass of GNOME's
`CcPanel`, declared in 38 lines, and GNOME's side needs 8 lines. If a release
changes the size of `CcPanel`, GLib refuses the page and says so.

Two limits: all of Lux's pages belong in this one library, because two Rust
libraries in one program clash, and their text isn't translated yet.

## The bridge

Mouse, touchpad and keyboard options are written to GSettings, and on GNOME
Mutter applies them. On Lux a small service has to:

- **Mouse and keyboard** (done the same day, `lux-bridge`): watch `org.gnome.desktop.peripherals.*` and
  `org.gnome.desktop.input-sources`, and set Wayfire's `[input]` options over
  its IPC, at login and on each change. `lux-shell` already has the call. Then
  delete `mouse` and `keyboard` from the hidden pages, and hide what Wayfire
  has no option for.
- **Displays:** harder. The page talks to `org.gnome.Mutter.DisplayConfig` on
  D-Bus, so the service has to offer that and translate it to
  wlr-output-management.

## What packaging takes

Installed to `/usr` beside GNOME Settings, some files have the same name: the
polkit policies and rules, the print helper, `gnome-keybindings.pc`, the
gettext rules, alert sounds, user pictures and a D-Bus interface file. A package has to
rename or drop them. On an image without GNOME Settings nothing clashes.

The polkit policies only work from `/usr/share/polkit-1`. Until there is a
package, Users and the other password options rely on GNOME Settings being
installed too: its policies have the same names.

## What was tried

In a private headless Wayfire with its own D-Bus buses, stand-ins for the
system services, and no way to reach the machine's own:

- Every kept page opened and was looked at in light style; Dock, Default Apps,
  Power and Appearance in dark too.
- The Dock page and a real `lux-dock`: icon size, magnification and Always Hide
  changed from the page, and icon size from the dock's menu, each showing up in the other.
  File watching wasn't available on the machine (its inotify limit was
  reached), so changes took a few seconds through GLib's polling.
- Search finds the Dock page and doesn't find hidden or removed pages. Asking
  for a hidden page by name opens the first page.
- Side by side with GNOME Settings 51.2.1: both run, each remembering its own
  page.
- The Bluetooth page with the real `gsd-rfkill`.

**Not tried:** a real login; anything that changes the machine (joining a
network, pairing, printers, users, the clock, the language); real audio; the
dock's Make Way for Windows, which needs Wayfire's IPC; aarch64.

The session got its polkit agent and desktop portals the same day, after these
tests. So also not tried: the password options with that agent, app
permissions with those portals, and switching to dark style with the app open.
The app follows that through the settings portal, which the test setup didn't
have: there the setting was written and the open app stayed light.

## If we stop

The alternative is an app of our own in Rust with libadwaita, for Lux's pages
only: the Dock page moves over almost unchanged. For network, Bluetooth,
sound, printers and users it would open GNOME's app or go without, since
rebuilding those is what the patches save. Reasons to switch: patches that
need redoing at every release, or GNOME making pages that can't work without its
shell.
