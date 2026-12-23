# Visual changes, checked

A list of 21 visual changes (L-01 to L-21) for apps, the shell, the launcher
and the login and lock screens, checked on 2026-12-23 against main (`caaec3b`)
and the installed versions: GTK 4.24.2, libadwaita 1.10.0, Wayfire 0.11,
gtklock 4.0.0, Vicinae 0.31.2, GNOME Settings 51.2.1. This page is the list as
Lux would build it. Where the two differ, this page is the corrected one.
L-03, L-04 and L-07 are built; `decisions.md` has what was decided on the way.

**How it was checked.** App rules: throwaway libadwaita windows in headless
sessions of their own, with the rules in the user's `gtk.css`, where Lux's
would be. Light, dark, high contrast and Large Text, at 100% and 167%, sizes
and colors read from screenshots. "Contrast" is the WCAG ratio; 4.5 is the
usual minimum for text, 3 for controls.

## Summary

- **Sound as written:** L-02, L-13, L-15; L-11 too. L-12 is already there.
- **Right idea, wrong rule or value:** L-01, L-03, L-04, L-05, L-07, L-08,
  L-16, L-17, L-18, L-20. Corrected below.
- **Against something settled, or more than a restyle:** L-06, L-09, L-10,
  L-14, L-19, L-21 and the dock part of L-04.
- **What Lux has already and the list says it doesn't:** the shade that keeps
  the top bar readable on a bright picture, dock corners per icon size, open
  tiles and the power menu as cards, set times for motion, title bars like
  libadwaita's.

## Decisions for Alex

1. **Accent colors (L-01): cap at 0.55?** White text passes on all nine at
   rest. On hover six fall short (3.9 at worst). In dark style, switches and
   checks get harder to tell from the background: blue goes from 4.2 to 3.2.
   At 0.50 hover passes too, but dark gets worse still (2.4 at worst).
   *Recommendation: 0.55.*
2. **CSS rules for app widgets (L-16, 17, 18, 20, 21).** The settled rule
   allows CSS only for header bars. Each new rule depends on libadwaita's inner
   structure, must be rechecked at every release, and doesn't reach Flatpak
   apps. *Recommendation: allow L-16, L-17, L-18 and L-20 with the rules
   below. Not L-21: the focus ring is already faint (2.3 in light), and
   thinner makes it fainter.*
3. **The dock: glass, or the panes' surface (L-04)?** "The dock stays glass"
   was decided on 2026-12-22; the list makes it 92% solid.
   *Recommendation: keep the glass.*
4. **Top bar on bright pictures (L-06): shade, or black text?** Main darkens
   the picture under the bar. The list switches to black text, or to the solid
   bar when neither color is readable. Of 55 Fedora and GNOME wallpapers, 21
   would get the solid bar (17 if only the picture behind the text counts).
   With today's shade 15 fall below 4.5. *Recommendation: the list's way,
   measured behind the text only, instead of the shade.*
5. **Pane motion (L-10): GNOME Shell's, or the list's?** The panes' 150 ms fade
   with a slight zoom was decided on 2026-12-23. The list has 180 ms with an
   8px slide. *Recommendation: keep today's.*
6. **AM or PM on the lock screen.** gtklock can't show it smaller than the
   time. *Recommendation: leave it out there, as phones do. The date line above
   stays.*
7. **Login and lock screen look (L-09).** White text over a dark shade in both
   styles today; the list wants a light veil with black text in light style.
   *Recommendation: take the list's selected account, field and measured veil,
   in both styles. Switching accounts from the lock screen: no.*
8. **Calendar events (L-14): now or later?** Works without an account, but
   needs Evolution Data Server: about 110 MB of memory, and up to 309 MB on
   disk. The image has no calendar app to add events with, or for
   "Open in Calendar". *Recommendation: later, as a feature of its own,
   together with choosing a calendar app.*
9. **Weather (L-19): now or later, and which location?** It sends the location
   to a weather service. *Recommendation: later, off until the user picks a
   city in Settings, never automatic location.*

## Tokens

| Token | Verdict |
| --- | --- |
| `--lux-surface` 92% | Fine. Today 88%, in `shell/src/surface.rs` |
| `--lux-line` | Keep it **inside** the edge, as now. Drawn outside, a dark pane's line disappears over a bright picture, because it is white at 10%; at 167% the two sides also came out different |
| `--lux-tile`, hover, pressed | Fine. Lux's names are `--lux-fill`, `-hover`, `-active`; keep those |
| `--lux-text-dim` | Dark needs **75%**, not 65%: over a white picture 65% gives 4.7 on hover but 3.9 pressed; 75% gives 5.7 and 4.6. Light at 60% passes everywhere (4.6 at worst) |
| `--lux-accent` | Use it for fills. For event dots and other small marks use `--accent-color`: capped blue on a dark pane is 3.2, red 2.9, purple 2.7 |
| `--lux-on-wallpaper`, `--lux-on-veil` | Only with L-06 and L-09 |
| `--lux-focus` | Is libadwaita's `--accent-color`; no new token |
| Radii 6, 9, 12, 20, padding 8 | Fine (L-03) |
| Dock radii | See L-08 |
| `--lux-shadow` | Fine, the same as libadwaita's menus |
| `--lux-ease` | Fine; Wayfire takes it as `cubic-bezier 0.25 0.46 0.45 0.94` |
| Type | Body text is 14.7px (11pt), not 15px. Give sizes in `rem`, so that Large Text works: 15px is about 1.02rem, 14px 0.955rem, 13px 0.886rem, 12px 0.818rem |

The list says today's faint text drops to 3.9 on a dark tile. It doesn't: with
today's 75% it is 5.1 on hover and 4.4 pressed.

**Time format.** *Do, changed. Small to medium, partly a feature.* Every format
is fixed to 24 hours today: `clock.rs`, `greeter/view.rs`, `session/lux-lock`.
Read `org.gnome.desktop.interface clock-format` in the shell and `lux-lock`,
ship `'12h'` as the image's default with a schema override, and show Settings'
format row again (`settings/patches/0002`). GNOME's own default is `'24h'`, so
without the override nothing changes. The login screen can't read the user's
choice and takes the system default. Vicinae formats its own clock
(`launcher_window.clock.format`), so its config must follow.
*Check:* both formats, midnight and noon, and the change while the shell runs.

## Each change

Sizes: **S** values or a few lines in one or two files; **M** new logic, or
several files; **L** a new data source, process or settings page.

### L-01 Accent colors that carry white text

**Do as written, if decision 1 is yes.** S. `theme/generate.py`.

```css
:root { --accent-bg-color: oklab(from @accent_bg_color min(l, 0.55) a b); }
```

- Follows a change of accent while the app runs, in light and dark. The list's
  table is right to within one step per channel.
- White on hover: green 3.9, teal 3.9, slate 4.0, yellow 4.1, blue 4.1, pink
  4.4; the others pass. Pressed, all pass.
- An app that sets `--accent-bg-color` itself on its window loses it, also when
  it sets it on a window class. One that uses `@define-color` keeps its hue, but
  capped. Files' gray list selection is set further in and is unaffected.
- The generator also has to cap the color in the Vicinae themes and `lock.css`
  under `accents/`. Leave `accents/*/color` alone: that is what `lux-bridge`
  reports to apps, which look for the nearest of GNOME's nine.
- *Check:* all nine in both styles, with switches and checks in dark.

### L-02 Readable secondary text

**Do as written.** S. `theme/generate.py`.

```css
:root { --dim-opacity: 75%; }
@media (prefers-color-scheme: dark) { :root { --dim-opacity: 55%; } }
@media (prefers-contrast: more) { :root { --dim-opacity: 90%; } }
```

- Light goes from 3.2 to 5.7 on a window, 5.4 on a sidebar. Dark (5.8) and high
  contrast (9.0 and 13.1) stay exactly as they were.
- The media rules only work in the user's `gtk.css`. Loaded by a program of its
  own they were ignored.
- `--dim-opacity` also sets shortcuts in menus and some icons.
- Vicinae's `muted` text is 55% in the generator: change it with this (L-05).

### L-03 Panes and tiles on Adwaita's corners

**Built** on 2026-12-23. **Do, changed.** M. `surface.rs`, `style.rs`, `command_center/`,
`notifications/`.

- Mostly values: corners 26 to 20, cards 17 to 12, pills to 9 or 12, padding 12
  to 8. A trial with CSS alone gave the look, apart from paddings set in code.
- Already there: open tiles as cards, one at a time; Bluetooth devices with
  connect; the power menu as a card with Suspend, Restart, Power Off and Log
  Out; scrolling. Only their looks change.
- The list leaves these out; keep them: the Settings button, the brightness and
  keyboard backlight sliders, the Dark Style, Airplane Mode and Do Not Disturb
  tiles, stacks of notifications and their expand button.
- The power menu asks only when something blocks it. Asking every time is a
  change of behavior; not recommended.
- The calendar is GTK's, which always shows six weeks. Five rows need a
  calendar of our own: do that with L-14, not here.
- *Check:* tiles unavailable, on, open and under the keyboard, at 167%.

### L-04 One surface for the whole shell

**Built** on 2026-12-23. **Do, changed; the dock is decision 3.** S. `surface.rs`.

The shared stylesheet exists and already covers panes, banners, OSD and
dialogs. Change its values as in Tokens. The dock and the capture toolbar have
stylesheets of their own.
*Check:* white and black pictures, both styles, every state.

### L-05 The launcher joins the shell

**Do, changed: generated, not written by hand.** S. `theme/generate.py`,
`session/wayfire.ini`.

- Two hand-written files would be overwritten at the next change of accent:
  `lux-bridge` installs generated themes. Add the keys for borders, footer,
  shortcut and selection to `vicinae_theme()`, and font, opacity and rounding
  to `VICINAE_SETTINGS`. All of the list's keys work in 0.31.2.
- **Missing from the list: blur.** At 92% what's behind shows through sharply.
  Add `app_id is "vicinae-zone"` to `blur_by_default`; "vicinae" is only its
  ordinary windows.
- The selected row came out within one or two steps of the theme's color, so
  it needs no correction.

### L-06 Top bar height, and text that follows the wallpaper

**Decision 4; the height can go first.** S for the height, M for the color.
`lib.rs`, `background.rs`, `panel.rs`, `style.rs`.

- "Disappears on a bright wallpaper" is out of date since the shade.
- The bar's height is one constant, `PANEL_HEIGHT`; panes and windows follow.
- Main measures the whole picture once for all screens. How a picture is
  cropped depends on the screen, so measure per screen, after cropping. The
  separate process that decodes the picture should do it. It is needed again
  when the picture, the style's picture, a screen or its scale changes.
- Lux's own wallpaper is dark there (0.01) and gives white text.
- The solid bar for maximized windows stays, and wins.
- There is no crossfade between wallpapers, so none has to be followed.
- *Check:* two screens with different shapes; a picture half black, half white.

### L-07 Hover, pressed and focus in the shell

**Built** on 2026-12-23. **Do, changed.** S. `surface.rs`, `style.rs`, `notifications/style.rs`.

Most shapes follow already. New: accent tiles get darker on hover instead of
lighter (white on it goes from 4.9 to 5.8; today 3.8 to 3.3), and one focus ring
everywhere. Use 2px like the apps, unless L-21 is chosen.

### L-08 Dock corners for each icon size

**Do, changed.** S. `dock/layout.rs` with its tests, `dock/style.rs`.

- There is a corner per size already: 15, 18 and 24. The list's 16, 18 and 22
  are a fine correction.
- 8px of padding makes the dock 52, 60 and 80 high instead of 48, 56 and 76.
  The space between icons is 4px today; 8 makes the dock wider, too.
- Leave out the hover fill "on the icon's own box": an icon covers it, so only
  bits at its corners would show. The dock shows names instead, as decided.
- *Check:* magnification, and the dot at each size.

### L-09 Login and lock screen

**Decision 7. Do changed, as two pieces of work.** M each. Lock:
`session/lock/lock.ui`, `theme/generate.py`, `session/lux-lock`,
`background.rs`. Login: `shell/src/greeter/`.

- They are two programs: gtklock (GTK3, no CSS variables or `color-mix`) and
  `lux-greeter` (GTK4). They can look alike but share only generated colors.
- The layout works in gtklock, tried with its real program: accounts 61% down
  with a grid of equal rows, account card, field and reserved message line.
- **Never put markup or long text in gtklock's time format.** It is shown as
  plain text, and a line wider than the screen ends the program. The session
  stays locked, but behind Wayfire's crash picture.
- The veil formulas hold: 20 to 53% on 55 pictures, and all but the brightest
  or darkest 2% of the area reach about 4.5. Lux's own wallpaper needs 53% in
  dark and 46% in light, not the drawings' 20 and 24, because of the snow.
  Today's shade is a fixed 56% at the bottom.
- `lux-shell` can measure for the lock screen when it makes its copy of the
  picture. The login screen can't read the user's picture, style or accent: it
  shows Lux's wallpaper, so its veil is a constant.
- Another account from the lock screen: gtklock has no such thing and greetd
  runs one session at a time. Use the list's fallback, only the locked account.
- Keep the login screen's session picker.
- *Check:* a wrong password, a long name, an expired password, two screens, and
  a screen unplugged while locked. In the VM and as `luxdev`.

### L-10 Motion

**Decision 5 for the panes. The rest: do, changed.** S.
`session/wayfire.ini`, `style.rs`.

| What | Today | Verdict |
| --- | --- | --- |
| Panes | 150 ms fade, zoom, 6px rise | Keep |
| Launcher | No animation | Add `app_id equals "vicinae-zone"` to `fade_enabled_for`. Tried, it follows the curve. The time is shared with the other fading overlays (`fade_duration`), and is the same both ways |
| Hover, press | libadwaita's 200 ms where it applies | Do |
| Lock to desktop | At once | Don't. Wayfire's session lock has no fade, so this means changing Wayfire's own plugin |
| Top bar turns solid | 200 ms | There already |

Wayfire's animations don't follow `gtk-enable-animations`. Turning them off
with it is a small addition to `lux-bridge`.

### L-11 Sidebar row height in Settings

**Do as written.** S. A patch in `settings/patches/`.

Built and measured: 43 to 36px, and every entry fits without scrolling in the
default window. Search results with a description still fit.

### L-12 Title bars for apps without their own

**Done already.** `compositor/plugins/lux-decoration/`. Shadow, colors,
corners, height and buttons are as listed. Three small differences from a
libadwaita window, S to fix:

- the faint light line around the window in dark style is missing;
- the separator is the bar's last pixel, not the first one below it;
- the close button is 2px further in.

Lux draws minimize and maximize too; the list mentions only close. Keep them.

### L-13 Accent swatches show the real colors

**Do as written, with L-01.** S. The same patch as L-11 or one beside it.
Built: all nine match the fill. GNOME's `style.css` has five of the nine classes
twice; the second set counts, but change both.

### L-14 Calendar events

**Decision 8. A feature.** L.

- Evolution Data Server, tried with no account and no network: it has a local
  calendar at once and answers over D-Bus, so GIO is enough, no new crate for
  that.
- Repeating events come back as their rule, not as days. Working out the days
  needs a crate or the C library `libecal`: a decision of its own.
- Online accounts are left out of Lux's Settings, so there would be only local
  events until that changes.
- Put the reading in a process of its own, not in `lux-notifications`: a
  calendar must not take the notifications down.

### L-15 An icon for the Apps button

**Do as written.** S. `panel.rs`, `style.rs`, an icon in the binary. The tiles
are sharp at 100%; at 167% their edges are slightly soft and the dot is round.
Set 16px: the bar makes its icons 14px. Keep the accessible name.

### L-16 Smaller switches

**Do, changed (decision 2).** S. `theme/generate.py`.

The listed rule gives 38 by 22: the on and off symbols inside are 16px and hold
the knob open. This gives 34 by 20 with a round 14px knob, everywhere tried:

```css
switch > slider { min-width: 14px; min-height: 14px; }
switch > image { -gtk-icon-size: 14px; }
```

Switch rows can be clicked anywhere. About two dozen switches in Settings
aren't switch rows, and some of those have only the switch to click.

### L-17 Tighter list rows

**Do, changed (decision 2).** S. `theme/generate.py`.

Rows are 55px today, not 50: padding and a line come on top. The listed rule
gives 49. For 44:

```css
row > box.header { min-height: 39px; }
row.spin spinbutton { min-height: 0; }
row.spin spinbutton > button.up,
row.spin spinbutton > button.down,
row.spin spinbutton > text { margin-top: 5px; margin-bottom: 4px; }
```

Entry, dropdown, slider and number rows are then all 44. Rows with a second
line go from 55 to 53. With Large Text they grow.

### L-18 Smaller caption and buttons in dialogs

**Do, changed (decision 2).** S. `theme/generate.py`.

Buttons are 44px high with a corner of 12 today, not 34 and 9. Sizes in px
ignore Large Text; these don't:

```css
dialog.alert .body { font-size: 0.886rem; }
dialog.alert .response-area > button {
  min-height: 24px; padding: 2px 12px; font-size: 0.955rem; border-radius: 9px;
}
```

- `border-radius` is an addition: without it the corner stays at 12.
- The dialog changes shape: with less wide buttons, two short answers sit side
  by side instead of stacked. That's the largest visible effect.
- 28px is a small target for the most important buttons on the screen.
- Older dialogs (`AdwMessageDialog`) aren't reached and stay as they are.

### L-19 Weather

**Decision 9. A feature.** L.

- `libgweather` is on the image already: `gnome-settings-daemon` needs it. It
  asks MET Norway, the US weather service or OpenWeatherMap, which needs a key.
  Read the services' terms on naming the source before shipping.
- It is a C library; whether a maintained Rust crate wraps it wasn't checked. A
  process of its own, not the panel's, keeps a crash or a slow network away from the bar.
- It needs a page in Settings for the city and the unit.

### L-20 Smaller text in menus

**Do, changed (decision 2).** S. `theme/generate.py`.

```css
popover.menu > contents { font-size: 0.886rem; }
popover.menu accelerator { font-size: 0.818rem; }
```

Rows stay 32px. The listed px sizes work but ignore Large Text. The rule also
reaches the lists of dropdowns and combo rows, which then are smaller than the
value shown in the row, and the shell's tray and dock menus.

### L-21 Thinner focus ring

**Don't (decision 2).** S. As listed, `*:focus-within` changes the 1px edge
around every window while something in it has the focus. It misses expanders,
whose ring is on an inner part. If it's wanted anyway, this has neither fault:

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

At 100% it is still two pixels, the outer one at half strength. The ring is 2.3
in light and 3.5 in dark today, under and just over the usual 3.

## What the list leaves out

- **OSD, banners, power and battery dialogs** use the shared surface and change
  with L-04. The OSD is a pill, and the dialogs' buttons are too: decide them
  with L-03. Suggested: the OSD stays a pill, the buttons get corner 9.
- **Capture toolbar and thumbnail:** own colors and corners (18 and 12); bring
  them along with L-03.
- **Tray and dock menus:** ordinary GTK menus, change with L-20.
- **Password prompt** (mate-polkit) and other GTK3 apps: none of the app rules
  reach them. They keep GTK3's sizes and text.
- **Flatpak apps** don't read the user's `gtk.css`, so L-01 to L-21 don't reach
  them. Accent and style do.
- **Open question 2:** yes, `gtk.css` loads at user priority, where the header
  bar rule is. The rules belong in the generator.

## Build order

1. **Theme generator:** L-01, L-02 and L-05, with L-13 and L-11 in the Settings
   patches. If decision 2 is yes, L-16, L-17, L-18 and L-20 as well.
2. **Shell surface:** L-04, then L-03 with L-07.
3. **On their own:** L-08; L-15 and the bar's height; the time format; L-10;
   the three details of L-12.
4. **L-06**, then **L-09**, which uses the same measuring.
5. **L-14 and L-19**, each planned as a feature.

1, 2 and 3 can go in parallel. The time format and L-09 share `lux-lock`, and
L-09 and step 1 share the generator: not at the same time. L-15, L-06 and L-03 all touch
`style.rs`: one after the other. When something here is decided, it goes to
`decisions.md`, and decision 2 also changes the styling rule in `CLAUDE.md`.

## Not tested

- Real screens, a real login, and Flatpak apps.
- Wi-Fi, Bluetooth, sound and battery parts of the panes: the test sessions had
  no such services.
- Fetching weather, and Evolution Data Server's size on the
  image itself (309 MB is what it adds to a toolbox without WebKit).
- The keyboard through the whole shell, and screen readers.
