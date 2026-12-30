# Visual changes, checked

Two lists of visual changes for apps, the shell, the launcher and the login and
lock screens, as Lux built them:

- **The first list** (L-01 to L-21), checked on 2026-12-23 against main
  (`caaec3b`) with GTK 4.24.2, libadwaita 1.10.0, Wayfire 0.11, gtklock 4.0.0,
  Vicinae 0.31.2 and GNOME Settings 51.2.1.
- **The second list** (`change-list-2026-12-26.md`, L-01 to L-24), built on
  2026-12-26. It has one look, near black with pastel accents, and four bigger
  parts: see-through app windows, events, weather and Lux's own Vicinae.

Where they differ, what counts is: Alex's answers (`decisions.md`,
2026-12-26), then what is measured here, then the second list.

**Where it was measured.** On 2026-12-26 mostly in headless sessions of their
own: `lux-dev` on Fedora 44 (GTK 4.22.5, libadwaita 1.9.4), on an Apple M2's
GPU; Settings in `lux-settings` on Fedora 45 (libadwaita 1.10.0). Sizes from the
first check were measured on libadwaita 1.10.0. **Nothing of 2026-12-26 was seen
on a real screen or in a real session.** "Contrast" is the WCAG ratio; 4.5 is the
usual minimum for text, 3 for controls.

## Decided

| Question | Answer |
| --- | --- |
| Light style | None. One near black dark style (2026-12-26) |
| Accent colors | Pastels, `oklch(from … 0.80 min(c, 0.09) h)` (2026-12-26). Replaces the cap at 0.55 |
| Secondary text in apps | Adwaita's own 55%; 65% with see-through windows. Replaces 75% and 55% |
| The dock | The panes' surface (the second list). Replaces the glass of 2026-12-23 |
| Top bar on bright pictures (L-06) | Black or white text, else a solid surface, measured behind the text only |
| Pane motion (L-10) | Stays GNOME Shell's |
| Focus ring (L-21) | Stays 2px |
| Dock hover fill (L-08) | None |
| AM or PM on the lock and login screens | No, only the numbers, as macOS (2026-12-26, later the same day; it had been yes) |
| Unlock fade | Yes, as a Lux plugin (2026-12-26) |
| Login and lock screen (L-09) | Field and measured veil; picture and name straight on the wallpaper, without a card (2026-12-26); dark veil and white text; no account switching |
| See-through app windows (L-23) | Behind a switch, off by default |
| Vicinae (L-24) | Built by Lux with a patch |
| Calendar events (L-14) | Real data, only where a calendar app brings Evolution Data Server |
| Weather (L-19) | Off until a city is picked, never automatic location |

## Tokens

As built. The shell's are in `shell/src/surface.rs`, apps' in
`theme/palette.toml` and `theme/generate.py`.

| Token | Value |
| --- | --- |
| Surface | `#171717` at 70% while `lux-glass` says it limits the brightness behind, else 92%. Also 92% at start, on any error, when the plugin goes, and with high contrast |
| Edge line | 1px, white at 14%, **inside** the edge. Drawn outside, a dark pane's line disappears over a bright picture, and at 167% the two sides came out different |
| Tile, hover, pressed | `--lux-fill`, `-hover`, `-active` (Lux's names, not the list's `--lux-tile`) |
| On an accent | `--lux-on-accent`, `#0a0a0a` |
| Dim text in the shell | 75%, not the list's 72%: measured in the first check, where 65% failed over a white picture |
| Radii | 6, 9, 12, 20; padding 8 |
| Type | Body text is 14.7px (11pt), not 15px. Sizes are in `rem`, so that Large Text works: 15px is about 1.02rem, 14px 0.955rem, 13px 0.886rem, 12px 0.818rem |

**Contrast, shell.** Text at rest in both panes, over a white and a black
picture, at 100% and 167%, and over white without the plugin: the lowest was
6.0 (the second line of a tile that's off, over white, at 100%). Not measured:
OSD, dialogs, dock label, previews, menus, hover and pressed.

**Surface over pure white, 70%, with `lux-glass`:** 47,47,47 (expected 46.7) at
scales 1 and 1.67.

**Contrast, apps.** White text on a pastel is about 1.9:1, a known trade-off;
the shell, the launcher, the lock screen and high contrast use `#0a0a0a`.

## Time format

State: **built**.

`org.gnome.desktop.interface clock-format` sets 12 or 24 hours for the top bar,
the launcher and the lock screen; Lux's default is 12 hours
(`20_lux.gschema.override`). Notifications show no time of day. The login screen
can't read the user's choice and takes the system default. Both the
lock and the login screen show only the numbers with 12 hours (L-09).

## Each change

### L-01 Accent lightness cap

State: **removed** on 2026-12-26; the pastels of L-22 replace it.

### L-02 Readable secondary text

State: **removed** on 2026-12-26. Apps have Adwaita's 55% again, which on a dark
window gave 5.8 when measured before. The light values are gone with the light
style.

### L-03 Panes and tiles on Adwaita's corners

State: **built** (2026-12-23, values checked again 2026-12-26).

- Corners 20 for panes, 12 for cards, 9 for buttons, 6 for small ones.
- "Clear All" keeps its corner of 12.
- The calendar is now Lux's own (`shell/src/notifications/calendar.rs`) and shows
  only the weeks of the month: arrow keys, Page Up and Down, scroll; the week
  starts as the locale says.
- The Dark Style tile is gone. Five tiles are left, so the last row has one tile
  and an empty half: **for Alex's eyes.**
- A pane open past midnight keeps the old "today" until it's opened again (as
  before).

### L-04 One surface for the whole shell

State: **built**, the dock included.

Panes, banners, OSD, dialogs, the dock with its labels and previews and the
launcher share the surface. The capture toolbar has its color and line but stays
solid: it draws over its own picture, so nothing behind it is blurred.

### L-05 The launcher joins the shell

State: **built**. Not seen at 70%.

One theme, `lux`, generated for both of Vicinae's slots (`lux-light` and
`lux-dark` are removed). `lux-bridge` writes `vicinae/lux-surface.json` with 0.70
with the limit, else 0.92. `vicinae-zone` is in `blur_by_default`. A nested
Vicinae didn't read that file before 2026-12-26.

### L-06 Top bar height, and text that follows the wallpaper

State: **built** (2026-12-23); since 2026-12-28 a maximized window doesn't change the bar.
Since 2026-12-29 it has a controls icon and what's playing (decisions), and Apps and the clock
reach the corners. The text color is measured to 320px at the left, for a long title.

- The bar is 30px. It takes black or white text by the picture behind the text
  (`shell/src/luminance.rs`, `legible.rs`), measured per screen.
- Over a window that reaches under it, with high contrast and on pictures
  neither color reads on, it is the panes' surface: 70% with the limit, solid
  `#171717` without it.

### L-07 Hover, pressed and focus in the shell

State: **built, with the 2px ring**. Hover and pressed on accent tiles take the
list's shades (darker, not lighter).

### L-08 Dock corners for each icon size

State: **built, without the hover fill**. Corners per icon size since
2026-12-23; now on the panes' surface.

### L-09 Login and lock screen

State: **built**: dark veil since 2026-12-23, without AM or PM and without a card since 2026-12-26.

- **Only the numbers** with 12 hours, on both screens, as macOS does it.
- **No card** behind picture and name: they stand on the darkened picture, the name
  white with the clock's shadow. Of several people on the login screen, the chosen one
  has a full picture and a bold name; the others' pictures are at 45% until the
  pointer is over them, and their names at weight 500, in the same white. The keyboard's
  focus is a white ring.
- **Both screens at the same height:** 11 of 18 rows down, with the pixels left over in
  the first rows, as GTK 3 divides them (`veil::account`).
- **"Enter password" in the lock screen's field** is a label over it: GTK 3 hides an
  entry's own while it has the focus, which this one always has.
- The login screen's field is at 92%: it's drawn over the program's own picture, which
  nothing blurs.
- One veil for every shape of screen (`decisions.md`, 2026-12-23, login and lock
  screen). **Never put markup or long text in gtklock's time format:** a line
  wider than the screen ends the program.
- No switching accounts from the lock screen.

*Not tested:* a real lock in `luxdev`'s session, unlocking there, the running image.

### L-10 Motion

State: **built**: launcher, hover and animations off (2026-12-23), the unlock
fade (2026-12-26). The panes stay as they were.

- **Fade:** 250ms, `cubic-bezier 0.25 0.46 0.45 0.94`, from the lock screen's
  last picture to the desktop (`lux-unlock`). With animations off there's none:
  the value was read back over Wayfire's IPC, the fade itself not watched.
- **A black cover while locked**, under the lock screen. It costs a short black
  at each lock: 42 to 95ms with the real `lux-gtklock` (3 runs). **For Alex's
  eyes.**
- **Tried**, headless with a recorder reading every frame: unlock, a locker
  killed and the next one, screens added, unplugged, turned, scaled, off and on,
  a second lock during the fade, the real `lux-gtklock`. No frame of the desktop
  while locked. Keys typed while locked didn't reach it; typed during the fade,
  they did. An independent review found no fault.
- One frame without any desktop was seen in the middle of a fade while a screen
  changed, not reproduced and not explained. It's after the unlock.

- **Before a sleep,** `lux-lock --wait` returns 0.2s after "locked", and waits for
  a locker that crashes as it starts to come back, until 3.7s. Tried under a real
  systemd in a container with a stand-in locker: locked at return with one or two
  crashes and with a locker needing 6s. One that never starts lets the computer
  sleep unlocked.

*Not tested:* a real password, a real monitor or lid, suspend and wake, swayidle
with logind, HDR, touch.

### L-11 Sidebar row height in Settings

State: **built**. 43 to 36px; every entry fits without scrolling in the default
window, and search results with a description still fit (libadwaita 1.10.0).

### L-12 Title bars for apps without their own

State: **built**. `lux-decoration` is dark only: `#171717` focused, `#131313`
unfocused, the light line inside the edge at white 14% as in `gtk.css`. Its
`color_scheme` and `light_*` options are gone. Minimize and maximize are drawn
too.

*Not tested:* the new colors beside a libadwaita window on a screen; the
drawing is rendered by the plugin's test.

### L-13 Accent swatches show the real colors

State: **built**. All nine match the pastel table (libadwaita 1.10.0).
GNOME's `style.css` has five of the classes twice; change both.

### L-14 Calendar events

State: **built**. Events show only where Evolution Data Server is installed: on the
image since 2026-12-26.

- `lux-events`, a process of its own, reads through `libecal`: repeats with
  exceptions, moved days and time zones are worked out by it. Read only.
  Cancelled events are left out.
- A dot on days with events, the chosen day's list under the calendar, one event
  open at a time, "Open in Calendar" only with such an app.
- **Differences from the list:** the reminder has Adwaita's alarm clock (no bell
  found among its icons); an event with nothing to show says "No details"; "Open
  in Calendar" opens the app, not that day or event.
- **Measured** with one small local calendar: Evolution Data Server's three
  processes 52 MB (PSS), `lux-events` 16. First answer 250ms, later 9. It starts
  when the pane is first opened and stays until logout.
- **Tried** with the real EDS 3.60.2 and a local calendar, at 100% and 167%: none,
  one deleted while the pane was open, eight, all day, a very long title, over
  midnight, a weekly event across the end of summer time with one day left out
  and one moved, a daily call in another time zone, keyboard only, the process
  killed.

*Not tested:* Din, online calendars, many or large calendars, a slow one (it
holds back all events, not the pane), a screen reader, Large Text, clicks with
the pointer, animations off, Fedora 45's EDS 3.62 with this code.

### L-15 An icon for the Apps button

State: **built** (2026-12-23). Sharp at 100%; slightly soft at 167%.

### L-16 Smaller switches

State: **built**. 34x20 with a round 14px knob, from
`switch > slider { min-width: 14px; min-height: 14px; }` and
`switch > image { -gtk-icon-size: 14px; }`. Seen on libadwaita 1.9.4 and 1.10.0.

### L-17 Tighter list rows

State: **built**. Rows of one line are 44: `row > box.header { min-height: 39px; }`
and 5px and 4px margins on spin rows' parts. On libadwaita 1.9.4 a row with a
subtitle is 55 and a number row 45 (53 and 44 on 1.10.0). No lines between rows
(L-22).

### L-18 Smaller caption and buttons in dialogs

State: **built**. `dialog.alert .body` at 0.886rem; answers 28 high with corner 9.
The dialog changes shape: two short answers sit side by side. `AdwMessageDialog`
isn't reached.

### L-19 Weather

State: **built**. A 16px icon and temperature in a button of its own. Since 2026-12-29
it opens a pane, 352px wide, with the hours and days ahead, and the calendar has no
five-day tile any more: the days ahead have a 12px icon left of the number, and the chosen
day's is beside its name with the high and the low.

- Data through libgweather, in a process of its own (`lux-weather`). A city from
  its offline list (4349 entries; Berlin is there, Rostock isn't); the forecast
  is for the city's **airport**. Every 30 minutes, 5 after a failure. Nothing is
  asked without a city. Values go after 3 hours.
- **Difference from the list:** a day's
  icon is the worst weather lasting a third of its daylight.
- MET Norway's credit is in the tooltip of the chosen day's weather and, with its link, on the Weather
  page of Settings. The US service gives none.
- **Tried:** the real service for Berlin (Germany) and Berlin (New Hampshire);
  made-up sun, rain, snow at -12 and fog at 104, at 100% and 167%; no network;
  the process killed (both parts gone, no gap).

*Not tested:* the 3 hour limit and days across time zones (unit tests only), a
screen reader, Large Text, a low screen, waking from sleep, a place without a
station near, Fedora 45 with this code.

### L-20 Smaller text in menus

State: **built**. `popover.menu > contents` at 0.886rem, shortcuts 0.818rem. Rows
stay 32. It reaches dropdown lists and the shell's tray and dock menus too.

### L-21 Thinner focus ring

State: **dropped**. As listed, `*:focus-within` changes the 1px edge around every
window. If wanted anyway:

```css
@media not (prefers-contrast: more) {
  *:focus:focus-visible:not(colorswatch),
  entry:focus-within, spinbutton:focus-within,
  row.entry.focused, row.spin.focused,
  tabbar tabbox > tabboxchild:focus-within:focus-visible,
  scale:focus:focus-visible > trough > slider,
  expander-widget:focus:focus-visible > box > title { outline-width: 1.5px; }
}
```

### L-22 Near black with pastel accents

State: **built**. The only style.

- **Apps:** `#171717` windows, `#101010` content, `#232323` menus and dialogs,
  white at 14% around windows, menus and dialogs, no lines between list rows.
  Accent and status colors are pastels. Accent text is white, `#0a0a0a` in high
  contrast. A program that forces the light style keeps Adwaita's plain one.
- **Beyond the list:** the row line rule covers rows inside an opened expander;
  an unfocused header bar stays `#171717` in apps, Lux's title bars get
  `#131313`.
- **All nine accents** matched the list's table exactly, on a switch and a
  suggested button, in the shell, and in the Settings swatches.
- **The dark style** is the schema default. `lux-bridge` always answers "prefer
  dark" through the portal and never writes the user's `color-scheme`. A stored
  light value stays for programs that read the setting themselves. A Flatpak
  GTK 3 app with a stored `gtk-theme` of `adw-gtk3` may stay light (not tried).
- **GTK 3 and Qt** get the dark palette; GTK 3 was seen with adw-gtk3 6.5.

*Not tested:* Qt, Large Text, the lock screen and title bars seen together with
the new files, Vicinae at its surface color, real screens.

### L-23 See-through app windows

State: **built, off by default** (Settings > Appearance).

- **The switch** (`~/.config/lux/windows.ini`) has `lux-glass` blur and limit
  app windows, and once it says it does, turns the link
  `~/.config/gtk-4.0/lux-windows.css`, which `gtk.css` imports, from
  `gtk-solid.css` to `gtk-see-through.css`. A `gtk.css` of the user's own stays, and
  the windows with it.
- **Open apps change at once**, both ways: GTK reads its style again when what the
  settings portal says about reduced motion changes. So `lux-bridge` announces the other
  value and at once the right one, 16 to 27ms later. Nothing is stored. An animation of 8s went on
  and ended normally, and Brave noticed nothing.
- **Which apps** (image, libadwaita 1.10, GTK 4.24): Files, Text Editor with its page,
  Ptyxis, Calculator, Decibels, Showtime, Din, Kiwi Weather and Penguin Mail;
  only the bars of Image Viewer and Documents, whose pictures and pages stay as they
  are. Solid: Brave, Guitarix and qpwgraph, which aren't GTK 4.
- **The terminal** takes its background from its own profiles, so `lux-bridge` sets those
  that were at 100% to 80% (70% until 2026-12-27, as the windows) and notes them in `~/.local/state/lux/terminal.ini`, to
  take back only what it set.
- **Rules beyond the list** (Alex allowed them): a sidebar sliding over content
  is solid (the text behind showed at 2.67:1, then 1.00). So are dialogs, whose
  text had the page behind it, and the knobs of sliders and switches, which let
  the track through. These rules, and those for
  Files, Text Editor and Penguin Mail, are in `theme/README.md`. libadwaita 1.10 renamed the
  sidebar's part, which had left it see-through again.
- **Text over a white picture**, in the VM: Files 13.4:1 (selected 9.7), Text Editor 7.3, the
  terminal 12.6, Penguin Mail 6.8, Decibels 5.2. The terminal's own dark colors lose a
  quarter there: red 2.1 (2.8 solid), purple 2.3 (3.1), blue 2.9 (3.9).
- **Measured** against a magenta background (libadwaita 1.9.4, GTK 4.22.5):
  `AdwDialog`, `AdwAlertDialog`, `AdwPreferencesDialog` and `AdwAboutDialog`,
  wide and narrow, at 100% and 167%. Dialog backgrounds and enabled knobs (off,
  on, hover, pressed) came out the same as in solid windows. Left as they are:
  dimmed text is a little brighter (about 134px of a dimmed entry title), and a
  disabled slider or switch shows the window behind.
- **A slow switch** (up to 11s seen) comes from the test host's limit of inotify
  instances (128 for a user, about 130 in use). A program that starts with none
  free looks at the file every 5s instead. With inotify the link turned in 5 to
  145ms, without in 3.5 to 4.8s (80 turns, all done). No code changed. How many a
  real session uses isn't measured.
- Page slides looked at in part, at 420px (Settings) and 380px (a demo): no page
  showed through another.
- **Clipping:** corner 15, none when maximized, tiled or fullscreen. Windows that
  say they're opaque are skipped; GTK leaves 15px at the sides out of that, so up
  to 16px at each edge may be missing.
- **Cost**, headless on an M2 at 2880x1800, three windows of 1000x600 at scale 2
  over a moving picture: 8.2ms a frame, 4.5 without glass, 14 with Wayfire's own
  blur (one run each, a moving GTK drawing, not a video).

*Not tested:* how it looks
over real blur on a screen, battery, a slower GPU, the closing fade of a
see-through window, two desktops logged in at once (apps started in the other one
are then see-through without blur).

### L-24 Colored section icons

State: **built**, Settings and Vicinae.

- **Settings:** each section's symbol in a pastel, in the sidebar, the narrow
  window and search results; clear with high contrast at 167% (libadwaita 1.10.0).
  Lux's own: Dock purple, Lock Screen yellow, Screen Capture red, Startup Apps
  orange, Weather blue. The Wi-Fi row wasn't seen (no network service).
- **Vicinae:** Lux's build takes the tiles off its symbols; app icons stay. Seen
  in the clipboard, power, file, terminal and restart commands, on Fedora 44.
  "Set Default Terminal" and a few like it have a fixed gray in Vicinae's code.

*Not tested:* the image stage and RPM, a build on Fedora 45, a crash in a real
session, extensions, dictation, snippets.

## What the lists leave out

- **OSD, banners, power and battery dialogs** use the shared surface.
- **Tray and dock menus** are ordinary GTK menus and change with L-20.
- **GTK 3 apps:** none of the size rules reach them. They have the palette, the
  accent color and Lux's header bars where they draw their own.
- **Flatpak apps** don't read the user's `gtk.css`, so none of it reaches them.
  Accent and style do.

## The image

Built on 2026-12-26 **stage by stage, on aarch64** (4.86 GB), looked at inside
with a throwaway container, and started in a VM. **`image/build.sh` was not run
through in one go** (it needs about 16 GB free; its
one try was stopped at 1455 MB free).

- **Proven:** every line of `image/Containerfile`'s stages for the compositor,
  the shell, the settings app, Vicinae and the final image, except that the final
  image's eight `COPY --from` lines took the saved results of the other stages.
  `bootc lint`: 13 passed, 1 warning (`var-tmpfiles`).
- **Seen inside:** no missing library in Lux's programs, plugins or Vicinae,
  except the three of `lux-events`, whose unit's condition says to skip it;
  `lux-glass` and `lux-unlock` with their metadata, both in `wayfire.ini`; both
  styles, the lock screen's dark one only, and `prefer-dark`.
- **Seen in the VM** (1280x800, drawn without a graphics chip): login with the
  password and AM or PM; panel, dock and panes; `lux-glass` with its limit on; the
  lock screen, a wrong password refused, the right one, and the fade; Lux's Vicinae;
  `lux-weather` running and `lux-events` skipped; no failed units. A sleep in the
  kernel's test mode locked first, and the password unlocked after it.
- **Not seen there:** the first picture on waking (the VM's graphics stayed off), a
  full suspend, how smooth it is, see-through windows, and weather with a city.
- **Not proven:** the whole build in one go, the newest base images, x86_64 and the
  preview apps' stages.

## Not tested

- Real screens, a real session as `luxdev`, and x86_64 for what was built on
  2026-12-26.
- Suspend and wake, with a lid and from the menu; look at the first picture on
  waking.
- Wi-Fi, Bluetooth, sound and battery parts of the panes: the test sessions had
  no such services. The OSD on 2026-12-26, `lux-polkit` (only built).
- Flatpak apps, Qt, Large Text in the new parts, the keyboard through the whole
  shell, and screen readers.
