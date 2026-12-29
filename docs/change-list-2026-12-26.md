# Lux: visual change list

Direction: **Tuned**. This file is complete on its own. The drawings of every screen are on the canvas "Lux visual directions", page "2 Tuned, refined".

**Status: one dark mode, nothing else**

- **Supported:** the near black dark mode with pastel accents (L-22). On the canvas its screens end in "black" and their files in `-black`.
- **Deprecated:** light mode, and the first dark mode built on `#222226`. Do not build them, and do not use the screens marked "Deprecated" on the canvas for colors. Their old values are in the appendix, only for reference.
- "Dark mode" in this list always means the supported one.

**For the agent building this**

- Where a drawing and this list disagree, this list wins. The drawings on page "2 Tuned, refined" use the real Adwaita Sans, but hand-drawn icons and sample content.
- All sizes are in logical pixels. Build only the supported dark mode, and check at 100% and 167%.
- Build in this order: L-22 with L-04 (all colors and shared shell tokens), L-23, L-13, L-03, L-05, L-15, L-06, L-07, L-08, L-14, L-19, L-09, L-10, L-11 with L-24, L-12, L-16, L-17, L-18, L-20, L-21. L-01 and L-02 are deprecated.
- L-16, L-17, L-18, L-20, L-21, L-22 and L-23 are the only changes to apps in general. L-11, L-13 and L-24 patch GNOME Settings, and L-24 also patches Vicinae. Everything else is the shell, the launcher's configuration or the compositor.
- Apart from the rules in L-16, L-17, L-18, L-20, L-21 and L-22, do not add CSS rules for libadwaita widgets, and do not add features that are not listed.

## Summary

Lux has one look: a near black dark mode with pastel accents. Apps keep Adwaita's layouts, corner sizes and controls, with darker neutral colors, and the shell is drawn from the same values, so both read as one system. A few CSS rules make switches smaller, list rows slightly tighter, the caption and buttons in dialogs and the text in menus smaller, and the focus ring thinner. The shell loses its oversized corners and pills, its surfaces and the app windows are see-through, and the launcher and lock screen join it. A Flatpak app that ignores all of this keeps the same shapes but looks lighter and solid.

**Principles**

1. **An inner corner plus its padding gives the outer corner.** The only sizes are 6, 9, 12, 15 and 20, plus the dock's own per icon size.
2. **The shell copies Adwaita, never the other way round.** The switch size (L-16), list row height (L-17), dialog caption and buttons (L-18), menu text (L-20) and focus ring width (L-21) are five exceptions, and the dark mode (L-22) needs three more rules. There are no other new CSS rules for apps.
3. **One surface.** Panes, dock, launcher and the login screen's field and selected account share one color, one edge line and one shadow. They are see-through at 70% (L-22), and so are app windows (L-23).
4. **Text passes 4.5:1 at rest over any wallpaper.** Color follows what is behind it. The one exception is white text on pastel buttons in apps (L-22).
5. **Hover fills the shape that is already there.**

## Levels

- **A** libadwaita variables
- **B** extra CSS rules for libadwaita widgets (only L-16, L-17, L-18, L-20, L-21 and L-22)
- **C** the shell's own surfaces
- **D** the compositor

## Tokens

### Apps (libadwaita)

The full CSS is in L-22. The values here are the solid ones; L-23 makes windows see-through. The shell copies these values.

| Name | Value | Used for |
|---|---|---|
| `--accent-bg-color` | the user's accent as a pastel, blue is `#97c1f7` | Suggested buttons, switches, checks, sliders |
| `--accent-fg-color` | `#ffffff`; `#0a0a0a` in high contrast | Button text and icons on the accent, checkbox and radio marks (L-22) |
| `--dim-opacity` | 65% with see-through windows (L-23), else Adwaita's 55% | Secondary text |
| `--view-bg-color` | `#101010` | Content |
| `--window-bg-color` | `#171717` | Window |
| `--sidebar-bg-color`, `--headerbar-bg-color` | `#171717`, same as the window | Sidebar, raised header bars |
| `--sidebar-backdrop-color` | `#131313` | Sidebar of an unfocused window |
| `--popover-bg-color`, `--dialog-bg-color` | `#232323` | Menus, dialogs |
| `--card-bg-color` | `#ffffff` at 3% | Cards, list boxes |
| `--window-radius` | 15px, Adwaita's own value | Windows |

### Shell colors

| Name | Value | Used for |
|---|---|---|
| `--lux-surface` | `#171717` at 70%, over the blur and the brightness limit in L-22; 92% without the limit | Panes, dock, launcher; login field and selected account |
| `--lux-line` | `#ffffff` at 14% | 1px edge of every surface |
| `--lux-tile` | `#ffffff` at 8% | Tiles, notifications, event cards, pane buttons, the arrow button in the login field |
| `--lux-tile-hover` | `#ffffff` at 12% | The same shapes on hover |
| `--lux-tile-active` | `#ffffff` at 20% | The same shapes when pressed |
| `--lux-text` | `#ffffff` | Text and icons |
| `--lux-text-dim` | `#ffffff` at 72% | Second lines, weekdays, other months |
| `--lux-accent` | pastel accent, blue is `#97c1f7` | Tiles that are on, volume, today, event dots |
| `--lux-on-accent` | `#0a0a0a` | Everything drawn on an accent |
| `--lux-on-wallpaper` | `#000006` over bright, `#ffffff` over dark | Top bar; follows the wallpaper |
| `--lux-on-veil` | `#ffffff` | Text and icons on the login screen, over the dimmed wallpaper (L-09) |
| `--lux-focus` | the accent at lightness 0.85, blue is `#a7d1ff` | 1.5px solid focus ring |

### Shell sizes

| Name | Value | Used for |
|---|---|---|
| `--lux-radius-small` | 6px | Buttons of 24px |
| `--lux-radius-control` | 9px | Buttons, calendar today, top bar buttons |
| `--lux-radius-card` | 12px | Tiles, notifications, event cards, pane buttons, login accounts and field |
| `--lux-radius-pane` | 20px | Panes, launcher (12 + 8) |
| `--lux-radius-dock` | 16, 18 or 22px | Dock at 36, 44 or 64px icons |
| `--lux-pad`, `--lux-gap` | 8px, 8px | Pane padding and gaps |
| `--lux-shadow` | `0 1px 5px 1px rgb(0 0 0 / 9%), 0 2px 14px 3px rgb(0 0 0 / 5%)` | Every surface; the same as an Adwaita menu |
| `--lux-ease` | `cubic-bezier(0.25, 0.46, 0.45, 0.94)` | All motion; the curve libadwaita uses |

### Shell type

Adwaita Sans everywhere. This is decided; it is already the system default, so there is no font to ship or set.

*Changed on 2026-12-29: Geist, Geist Serif and Geist Mono (`docs/decisions.md`).*

| Style | Size | Weight | Used for |
|---|---|---|---|
| Body | 15px | 400 | Notification text, calendar days |
| Heading | 15px | 700 | Notification title, day heading above events, selected account on the login screen (the others are 600) |
| Button | 15px | 600 | "Clear all", month and year |
| Tile label | 14px | 600 | Command center tiles, event titles, "Other User..." and the keyboard layout on the login screen |
| Menu item | 13px | 400 | Rows in the power menu and in open tiles; the connected device is 600 |
| Event detail | 14px | 400 | Place and reminder in an open event |
| Caption | 12px | 400 | Second lines, weekdays, time of a notification; the app name is 600 |
| Clock | 15px | 500, even-width digits | Top bar, with AM or PM |
| Lock date | 22px | 600 | Lock screen |
| Lock clock | 104px | 700, even-width digits | Lock screen |
| Lock clock, AM or PM | 36px | 600 | Lock screen, 10px after the time, on the same baseline |

### Time format

- The default is the 12-hour clock with AM or PM, everywhere the shell shows a time: top bar ("Wed Dec 23 11:14 AM"), lock screen, launcher, events and notifications.
- No leading zero on the hour, a space before AM or PM, and capitals without periods.
- A range names AM or PM once when both ends share it ("3:00 to 4:00 PM"), and twice when they differ ("11:30 AM to 12:30 PM").
- Ship it as the default of GNOME's own setting, `org.gnome.desktop.interface clock-format` set to `'12h'`. If the user picks 24-hour in Settings, every one of these places follows and AM or PM disappears.
- Notification text comes from the app that sends it, so the shell does not rewrite times in it.

### The nine accents

The user still picks one of the nine. Each is shown at the same lightness, with its color softened.

| Accent | Adwaita | Lux | Dark text on it |
|---|---|---|---|
| Blue | `#3584e4` | `#97c1f7` | 10.6 |
| Teal | `#2190a4` | `#74cde0` | 10.9 |
| Green | `#3a944a` | `#97ce9c` | 10.9 |
| Yellow | `#c88800` | `#e0b67b` | 10.5 |
| Orange | `#ed5b00` | `#f0ab90` | 10.3 |
| Red | `#e62d42` | `#f2a7a4` | 10.2 |
| Pink | `#d56199` | `#eca6c4` | 10.2 |
| Purple | `#9141ac` | `#d5ace5` | 10.2 |
| Slate | `#6f8396` | `#abc1d5` | 10.7 |

## Changes

L-01 to L-12 are ordered by effect for the effort. L-13 to L-24 were added later. The build order is at the top.

### L-01 Accent lightness cap: DEPRECATED

Do not build. L-22 replaces it with pastel accents. The old rule is in the appendix.

### L-02 Readable secondary text: DEPRECATED

Do not build. It only fixed light mode. In dark mode Adwaita's own 55% already passes 4.5:1, so Lux sets nothing. The old rule is in the appendix.

### L-03 Panes and tiles on Adwaita's corners

- **Area:** shape, command center and notifications
- **Today:** panes 26px, cards 17px, tiles and buttons full pills, 12px padding.
- **Becomes:**
  - Pane: corner 20, padding 8, gaps 8, width still 384, so cards grow from 360 to 368 wide.
  - Pane position: 8px from the right screen edge and 8px below the top bar. Only one pane is open at a time; the drawings show both side by side to compare.
  - Command center, top to bottom: button row, volume row, tiles in two equal columns.
  - Volume row: 32 high, a 4px track in the text color at 15%, filled part in `--lux-accent`, a round 18px knob, and a 26px arrow button with corner 9.
  - Tile: 48 high, corner 12. The icon is 16px, 13px from the left, with 11px between icon and text. The arrow part is 32 wide. A tile that is on is filled with `--lux-accent`, and its icon and both lines are `--lux-on-accent`.
  - Split tile: a 1px divider, inset 10px top and bottom, in `--lux-on-accent` at 35% when on and `--lux-line` when off.
  - Open tile, drawn for Bluetooth: clicking the arrow part turns the arrow to point down and opens a card under that row of tiles, across both columns. The tiles below move down. The card is `--lux-tile`, corner 12, with the usual 8px gaps.
  - Rows in the open card: 40 high, a 16px icon 13px from the left, an 11px gap and 13px text. The connected device comes first, at 600, with "Connected" in caption style and a 14px check 12px from the right. Other paired devices follow. Last comes a 1px `--lux-line`, inset 13px left and 12px right, then "Bluetooth Settings", aligned with the device names.
  - Behavior, suggested: clicking a device connects or disconnects it. Clicking the arrow again closes the card, and only one tile is open at a time. The main part of the tile still turns Bluetooth on and off. Opening and closing takes 180ms with `--lux-ease`, and is instant with animations off. If the pane would pass 8px above the bottom of the screen, it scrolls. Wi-Fi and Power Mode use the same card with their networks and modes. Screen readers get the expanded or closed state.
  - Screenshot, lock and power: 36 by 36, corner 12.
  - Power menu: clicking the power button fills it with `--lux-tile-active` and opens a card between the button row and the volume row. Everything below moves down. The card and its rows look like the open Bluetooth card: `--lux-tile`, corner 12, rows 40 high, 16px icon, 13px text. In order: "Suspend", "Restart…", "Power Off…", a 1px `--lux-line`, "Log Out…". The entries are suggested; keep any that Lux has today and leave out what the device does not support.
  - Power menu behavior, suggested: Suspend acts at once, and the three with an ellipsis ask first. Clicking the power button again or pressing Escape closes the card. Only one card is open at a time, so opening this one closes an open tile, and the other way round. The drawings show it together with Bluetooth only to compare. Motion, scrolling and screen reader state are the same as for an open tile.
  - Notification: corner 12, padding 9 top, 12 sides, 10 bottom. First line: 14px icon, app name and time in caption style, 8px apart. Then the title, then the text. Its close button is 24 by 24, corner 6, 7px from the top right.
  - "Clear all": 30 high, corner 9, on the right.
  - Notification pane, top to bottom: notifications, "Clear all", calendar, forecast (L-19), events (L-14).
  - Calendar: month and year each sit between two 28px arrow buttons with corner 9. Weekday row 24 high, day rows 28 high, seven equal columns. Today is 28 by 28, corner 9, filled with `--lux-accent`, its number in `--lux-on-accent` and bold. Days of other months use `--lux-text-dim`. Show only weeks that contain a day of the month, so December 2026 has five rows, not six.
- **Why:** a tile now has the same corner as a card in Settings. This is the change people will notice most.
- **Level:** C
- **Risk:** low
- **Check:** put the command center over a Settings card and zoom in. The corners match, and the gap between tile and pane edge stays 8px all the way around the corner.

### L-04 One surface for the whole shell

- **Area:** color and depth
- **Today:** window color at 88% and a 1px line at 10%. The launcher differs.
- **Becomes:** the shell tokens above, in one stylesheet that every shell surface loads. All of them get `--lux-surface`, `--lux-line`, `--lux-shadow` and the two text colors. Blur stays behind these surfaces only. The line is drawn 1px outside the edge.
- **Why:** one set of values keeps every surface alike. The worst case for faint text is 4.6:1, on a pressed tile over pure white with the brightness limit from L-22.
- **Level:** C, with the blur from D as today
- **Risk:** low
- **Check:** set a pure white, then a pure black wallpaper, and open both panes. Every line of text stays at 4.5:1 or more. Repeat at 167%; the edge line is even on all four sides.

### L-05 The launcher joins the shell

- **Area:** launcher (Vicinae)
- **Today:** its own font, dark hairlines, 10px corners. The dark lines match Vicinae's bundled Adwaita Light theme, which sets every border to `#848485`.
- **Becomes:** one small theme that inherits the bundled dark Adwaita one and overrides only what differs. Put it in `~/.local/share/vicinae/themes/lux.toml`, or ship it in the matching system folder.

  Its `[meta]` block has `name = "Lux"`, `variant = "dark"` and `inherits = "libadwaita-dark"`. The rest:

  | Key | Value |
  |---|---|
  | `colors.core.background` | `#171717` |
  | `colors.core.foreground` | `#ffffff` |
  | `colors.core.accent` | the pastel of the user's accent, blue is `#97c1f7` |
  | `colors.core.secondary_background`, `colors.main_window.footer` background | `#252525` |
  | `border` in `colors.core`, `colors.main_window` and `colors.shortcut` | `#373737` |
  | `colors.text`: `muted`, `placeholder` | `#b5b5b5` |
  | `colors.text.danger` | `#ffb7b0` |
  | `colors.text.selection` foreground | `#0a0a0a` |
  | `colors.list.item.selection`: `background` | `#2e2e2e` |
  | `colors.list.item.selection`: `secondary_foreground` | `#b5b5b5` |
  | `colors.accents`: `blue`, `cyan`, `green`, `yellow` | `#97c1f7`, `#74cde0`, `#97ce9c`, `#e0b67b` |
  | `colors.accents`: `orange`, `red`, `magenta`, `purple` | `#f0ab90`, `#f2a7a4`, `#eca6c4`, `#d5ace5` |

  The theme alone does not give pastel icons. Vicinae puts its built-in icons on tiles, forces those tiles to a medium tone and draws a light symbol on them. L-24 has the small patch that removes the tiles.

  In the Vicinae config, both slots point to the one theme, so the launcher never falls back to a light one:

  ```jsonc
  "font": { "normal": { "family": "Adwaita Sans" } },
  "theme": {
    "light": { "name": "lux" },
    "dark": { "name": "lux" }
  },
  "launcher_window": {
    "opacity": 0.70, // 0.92 without the brightness limit in L-22
    "rounding": 20,
    "client_side_decorations": { "enabled": true, "border_width": 1 }
  }
  ```

- **Why:** the launcher is the one surface that looks like another product, and this takes only configuration.
- **Level:** C, configuration only
- **Risk:** low. The theme has not been run, so check its keys against the installed version. `launcher_window.rounding` needs Vicinae 0.22.1 or newer; before that, use `client_side_decorations.rounding`. Row corners are fixed at 10px. Lux has to rewrite `accent` when the user changes the accent.
- **Check:** open it over a pane. Font, line color and corners match, and the selected row is gray. Sample the selected row on screen: with opacity below 1 Vicinae may blend it lighter than the theme value, so adjust that one color by eye if needed.

### L-06 Top bar height, and text that follows the wallpaper

- **Area:** top bar
- **Today:** always white, so it disappears on a bright wallpaper. The bar is 26 high, so the fill of an open button nearly touches its edges.
- **Becomes:** when the wallpaper, the scale or the display changes, measure the relative luminance of the 30px strip behind the bar.
  - Mean above 0.18: `#000006`. Otherwise `#ffffff`.
  - If the chosen color falls below 4.5:1 at the 10th or 90th percentile of the strip, use the solid bar you already have for maximized windows.
  - The solid bar is no longer solid: it is `--lux-surface` over blur and the brightness limit, with `#ffffff` text, so it matches maximized windows (L-23). Without the limit it is `#171717`.
  - Bar: 30 high, up from 26. Panes and maximized windows move down with it.
  - Buttons: 24 high, corner 9, centered, so their fill sits 3px from the top and bottom of the bar. They stay clickable up to the screen edge. The open one gets the text color at 12% over bright, 18% over dark. Padding inside a button is 9px, 6px from the bar's ends and 4px between buttons. The Apps button is L-15.
- **Why:** black and white text are equally readable at a luminance of about 0.18, so this one threshold is enough.
- **Level:** C
- **Risk:** medium. A busy photo will often get the solid bar. That is intended, but you may be surprised how often.
- **Check:** try a white, a black, a mid gray and a busy photo wallpaper. The clock is always readable. Do it with two displays that have different wallpapers.

### L-07 Hover, pressed and focus in the shell

- **Area:** controls, shell
- **Today:** hover shapes do not always follow the shape they belong to.
- **Becomes:** no separate hover shape anywhere.
  - Hover uses `--lux-tile-hover`, pressed uses `--lux-tile-active`, on the element's own corner.
  - An accent tile gets `#0a0a0a` at 10% over it on hover and `#000006` at 20% when pressed. Its dark text stays above 4.5:1.
  - Icon buttons with no fill at rest get the same hover fill, corner 9, or 6 at 24px.
  - Focus: a 1.5px solid ring in `--lux-focus`, drawn inside the edge, only for keyboard focus. On an accent tile the ring is `--lux-on-accent`.
  - Disabled: 50% opacity.
- **Why:** it is the rule you asked for, and it makes keyboard use clear.
- **Level:** C
- **Risk:** low
- **Check:** press Tab through the whole command center. The ring is visible at every stop and its corners match the element's.

### L-08 Dock corners for each icon size

- **Area:** dock
- **Today:** one shape for all sizes.
- **Becomes:** padding 8, gaps 8, 10px from the bottom as today.

  | Icons | Dock corner | Dock height |
  |---|---|---|
  | 36 | 16 | 52 |
  | 44 | 18 | 60 |
  | 64 | 22 | 80 |

  Hover: a `--lux-tile-hover` fill behind the icon, on the icon's own box, with the dock corner minus 8. Running app: a 4px dot in `--lux-text`, centered 2px above the bottom edge.
- **Why:** a typical app icon has corners of about 22% of its size. Adding 8 makes the dock follow the icons at every size.
- **Level:** C
- **Risk:** low
- **Check:** switch between the three sizes. The dock never looks rounder or squarer than its icons.

### L-09 Login and lock screen

- **Area:** login and lock screen, which share one layout
- **Today:** the right structure, but account names and small text sit on whatever the wallpaper has behind them, the selected account is hard to see, and the field is a full pill.
- **Becomes:** the same structure, centered on the screen, with no pane around it.

  | Part | Position and look |
  |---|---|
  | Date | 22px, 600, 66px from the top |
  | Clock | 104px, 700, right below the date, with AM or PM after it at 36px, 600 |
  | Accounts | One row, centered. Each is 120 wide with 4px between, 10px padding above and below, corner 12, a round 56px avatar and the name 8px below it, 15px at 600. Long names end in an ellipsis |
  | Selected account | Filled with `--lux-surface`, `--lux-line` and `--lux-shadow`, text in `--lux-text` at 700 |
  | Password field | 240 by 36, 16px below the accounts and centered on the screen, not under the selected account. Corner 12, `--lux-surface`, `--lux-line`, `--lux-shadow`, placeholder "Enter password", a 24px arrow button with corner 6 |
  | Message | 14px, 500, 8px below the field, such as "Wrong password. Try again." Its 20px line is always reserved, so nothing jumps |
  | Other User... | 30 high, corner 9, 14px side padding, 14px at 600, 32px below the message, `#171717` at 40% |
  | Keyboard layout | Bottom left, 16px from the edges, 36 high, 14px at 600 ("US") |
  | Suspend, Restart, Power off | Bottom right, 16px from the edges, 36 by 36 each with 16px icons, 8px apart, corner 12, no fill at rest |

  On a 1280 by 800 screen the accounts start 488px from the top. On other sizes keep them at 61% of the height.
- **Keeping text readable:** dim the wallpaper instead of adding a pane. Everything directly on it uses `--lux-on-veil`.
  - Measure gray values from 0 to 1 behind the clock, the account area and the two bottom corners, once per wallpaper and screen size.
  - Lay black over the wallpaper at `max(0.20, 1 - 0.465 / hi)`, where `hi` is the 98th percentile.
  - The result is always between 20% and 54%. The drawing uses 20%. If measuring is not possible, use 55%.
- **Behavior:** hover fills an account or a corner button with `#171717` at 40%, pressed at 60%. Focus follows L-07. Picking an account selects it, clears the field and moves the cursor there. With more accounts than fit, the row scrolls sideways. Buttons without text get a tooltip and an accessible name.
- **Login or lock:** on the lock screen the account that locked it is selected first. Choosing another account or "Other User..." hands over to the login manager, and the locked session stays locked. If the lock screen cannot do that, show only the locked account and leave out "Other User...".
- **Not specified:** a session picker was not in the reference. If more than one session is installed, the login manager still needs one.
- **Why:** it keeps the structure you chose, and dimming only as much as needed keeps the wallpaper visible.
- **Level:** C
- **Risk:** low for the look, medium for switching accounts from the lock screen
- **Check:** use a white, a black, a mid gray and a busy wallpaper. All small text stays at 4.5:1 or more. Try one, four and ten accounts, a very long name and a wrong password. Reach everything by keyboard.

### L-10 Motion

- **Area:** motion, shell
- **Today:** no values given.
- **Becomes:** `--lux-ease` for everything.

  | What | Time | How |
  |---|---|---|
  | Pane opens | 180ms | Fades in and slides down 8px |
  | Pane closes | 120ms | Fades out, no slide |
  | Launcher opens and closes | 120ms | Fades |
  | Hover, press, toggle | 200ms | Color only |
  | Lock to desktop | 250ms | Fades |
  | Top bar turns solid | 200ms | Color only |

  With `gtk-enable-animations` off, everything switches at once.
- **Why:** the curve and the 200ms are libadwaita's own, so shell and apps move alike.
- **Level:** C and D
- **Risk:** low. If the launcher is a layer surface, its fade has to come from the compositor.
- **Check:** open and close a pane quickly five times. It never queues or jumps. Turn animations off and repeat.

### L-11 Sidebar row height in Settings

- **Area:** density, your patched GNOME Settings
- **Today:** sidebar rows are 43px. The cause is a 12px margin above and below each entry in `shell/cc-panel-list.c`.
- **Becomes:** change both values, `gtk_widget_set_margin_top` and `gtk_widget_set_margin_bottom`, from 12 to 8. The row then falls to libadwaita's own 36px minimum. List rows are L-17.
- **Why:** Files already has 36px sidebar rows, so Settings looks loose next to it. About two more entries fit without scrolling.
- **Level:** C, a two-number patch in an app you already patch
- **Risk:** low. It is one more line to carry when you update to a new GNOME release, so drop it if it ever conflicts.
- **Check:** put Settings next to Files. The sidebar rows have the same height. Search in Settings too; results with a second line still fit.

### L-12 Title bars and shadows for apps without their own

- **Area:** compositor
- **Today:** not specified.
- **Becomes:** copy what libadwaita draws, so these windows blend in.
  - Title bar: 38 high, solid `#171717`, title 15px 700 centered. Top corners 15, bottom corners square.
  - Close button on the right: 22 round, text color at 10%, 15% on hover, 30% pressed. The clickable area is at least 24.
  - Unfocused: bar in `#131313`, its contents at 50% opacity.
  - Shadow, focused: `0 0 14px 5px` black at 15%, `0 0 5px 2px` black at 10%, `0 0 0 1px` black at 5%.
  - Shadow, unfocused: `0 0 10px 5px` black at 8%, `0 0 0 1px` black at 5%.
  - Maximized: no shadow, no corners.
- **Why:** libadwaita apps already draw exactly this themselves. Today's unfocused look stays.
- **Level:** D
- **Risk:** medium. Do not add a shadow to windows that draw their own, or they will have two.
- **Check:** place an app without its own title bar next to Files. Shadow, height and corners match, focused and unfocused.

### L-13 Accent swatches in Settings show the real colors

- **Area:** color, your patched GNOME Settings
- **Today:** the nine swatches in Appearance use Adwaita's colors directly, so the user would pick a strong blue and get a pastel one.
- **Becomes:** the nine color classes in `shell/style.css` use the same formula as L-22. For blue, and the same for the other eight:

  ```css
  .blue { --accent-bg-color: oklch(from var(--accent-blue) 0.80 min(c, 0.09) h); }
  ```

- **Why:** a swatch should show the color you get.
- **Level:** C, a small patch in an app you already patch
- **Risk:** low. Ship it together with L-22.
- **Check:** pick each accent. The swatch and a switch on the same page have the same color.

### L-14 Calendar events in the notification pane

- **Area:** notifications
- **Today:** the calendar shows days only.
- **Becomes, as drawn:**
  - **Day with events:** one 4px round dot, centered, 2px above the bottom of the day's 28px cell. It is `--lux-accent`, or `--lux-on-accent` on today, which is filled with the accent. One dot, however many events there are.
  - **List under the calendar and forecast:** a heading, "Today", in heading style, 20 high and 6px from the sides. Below it, one card per event, 8px apart.
  - **Closed event:** `--lux-tile`, corner 12, 48 high. A 16px calendar icon 13px from the left, 11px gap, title in tile label style, time below it in caption style with even-width digits ("12:30 to 1:30 PM"), and a 14px down arrow 12px from the right.
  - **Clicked event:** the same card grows and the arrow points up. Under the 48px row comes a 1px `--lux-line`, inset 13px left and 12px right, then the details with 10px above and 12px below.
  - **Details:** place with a pin icon and reminder with a bell icon ("Meeting room 2", "10 min before"), each a 16px icon and 14px text, 4px apart. A row with no value is left out.
  - **"Open in Calendar":** bottom right of the details, 30 high, corner 9, 14px side padding, `--lux-tile`, 14px at 600.
- **Not drawn, suggested so nothing is left to guess:**
  - The whole 48px row is the button. Clicking it again closes it. Only one event is open at a time.
  - Clicking another day shows that day's events. The heading becomes its date, such as "Fri Dec 25", and the day gets a `--lux-tile` fill with corner 9. While it is selected, its event dot is `--lux-text` instead of the accent. Today keeps its accent.
  - A day without events shows "No events" in `--lux-text-dim`. All-day events come first, with "All day" as the time.
  - The pane never goes past 8px above the bottom of the screen. If the content is taller, it scrolls inside the pane.
  - Opening and closing takes 180ms with `--lux-ease`, and is instant with animations off.
  - Hover, pressed and focus follow L-07. Screen readers get the expanded or closed state.
- **Why:** you see what the day holds without opening an app, and an event looks and behaves like the tiles around it.
- **Level:** C
- **Risk:** medium. The look is simple; the work is in reading the user's calendars (see open question 4). Keep it read-only: adding and editing stay in the calendar app.
- **Check:** use a day with no events, one, and eight, plus one all-day event and one with a very long title, which should cut off with an ellipsis. Open an event by keyboard.

### L-15 An icon for the Apps button

- **Area:** top bar
- **Today:** the word "Apps" in bold.
- **Becomes:** a 16px symbolic icon, three tiles and a dot. The button is 24 high with 9px side padding and corner 9, so 34 wide. It takes the top bar's text color from L-06.

  ```svg
  <svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
    <rect x="2" y="2" width="5" height="5" rx="0.6"/>
    <rect x="2" y="9" width="5" height="5" rx="0.6"/>
    <rect x="9" y="9" width="5" height="5" rx="0.6"/>
    <circle cx="11.5" cy="4.5" r="2.7"/>
  </svg>
  ```

  Ship it as a symbolic icon, for example `lux-apps-symbolic.svg`, so it recolors with the text. The button keeps the accessible name "Apps" and gets a tooltip, "Apps".
- **Why:** it matches the icons on the other side of the bar and needs no translation.
- **Level:** C
- **Risk:** low. It is only a button icon, not a logo for Lux.
- **Check:** look at it at 100% and 167% over a bright and a dark wallpaper. The tiles stay sharp and the dot stays round. A screen reader says "Apps".

### L-16 Smaller switches

- **Area:** controls, apps
- **Today:** Adwaita's switch, 46 by 26 with a 20px knob.
- **Becomes:** 34 by 20 with a 14px knob. The 3px padding, colors, states and motion stay. GTK works out the width from the knob, so one rule is enough:

  ```css
  switch > slider { min-width: 14px; min-height: 14px; }
  ```

- **Why:** a lighter switch that takes less attention in a 44px row.
- **Level:** B
- **Risk:** low to medium. Flatpak apps that do not load the Lux CSS keep 46 by 26, a clear difference side by side. At 20 high the switch is a small target by itself, so the whole row should toggle it.
- **Check:** measure a switch in Settings at 100% and 167%, on and off. It is 34 by 20, and the knob is round. Click the row's label; the switch toggles.

### L-17 Tighter list rows

- **Area:** density, apps
- **Today:** libadwaita gives list rows a minimum height of 50px.
- **Becomes:** 44px. Side padding, text size, and card corners stay. The lines between rows go (L-22). Rows with a second line or tall content still grow to fit.

  ```css
  row > box.header { min-height: 44px; }
  ```

  Confirm this selector against the installed libadwaita version before shipping; it has not been tested. Entry and button rows may set their own minimum height. If they do, bring them to 44 too.
- **Why:** more settings fit on a page, and lists sit closer to the 36px sidebar rows.
- **Level:** B
- **Risk:** low to medium. Flatpak apps that do not load the Lux CSS keep 50. If the selector changes in an update, rows fall back to 50.
- **Check:** open Dock in Settings at 100% and 167%. One-line rows with a switch, a dropdown or a slider are 44 high, and nothing touches the edge of a row. Check a row with a subtitle and an entry row as well.

### L-18 Smaller caption and buttons in dialogs

- **Area:** type, apps
- **Today:** the text under a dialog's title uses the app's body size, and the buttons are drawn 34 high or more.
- **Becomes:** the caption is 13px. The buttons are 28 high with 14px text; their corner stays 9, and they still share the width equally. The title, the dialog's padding and the text color stay.

  ```css
  dialog.alert .body { font-size: 13px; }
  dialog.alert .response-area button { min-height: 24px; padding: 2px 12px; font-size: 14px; }
  ```

  Confirm both selectors against the installed libadwaita version before shipping; they have not been tested. They should reach only the text and answer buttons of alert dialogs, not other text or buttons. Measure a button: it should be 28 high at 100% and 167%, also when buttons stack in a narrow dialog.
- **Why:** the question in the title stands out, and the explanation and buttons step back.
- **Level:** B
- **Risk:** low to medium. Flatpak apps that do not load the Lux CSS keep their size. If the selector changes in an update, the text falls back to body size. A fixed size may also ignore the Large Text setting, so test that.
- **Check:** open Empty Trash in Files at 100% and 167%. The caption is 13px and readable. Turn on Large Text; if the caption does not grow, use a relative size that gives 13px at the default setting.

### L-19 Weather in the top bar and a forecast under the calendar

- **Area:** top bar and notifications
- **Today:** neither exists. This is a new feature, not only a restyle.
- **Becomes, as drawn:**
  - **Top bar:** a 16px symbolic weather icon and the current temperature ("7°"), 6px apart, inside the clock button and 12px before the date. Clock style, even-width digits, and the top bar's text color from L-06. Clicking it opens the notification pane, like the clock.
  - **Forecast:** one tile between the calendar and the events, `--lux-tile`, corner 12, 48 high, padding 7 top and bottom and 4 at the sides. Five equal columns, starting with today.
  - **Each column, centered:** weekday in caption style and `--lux-text-dim`. 2px below it, a 16px icon, the high at 600 in `--lux-text` and the low at 400 in `--lux-text-dim`, 5px apart. All text is 12px on 16px lines.
  - Icons are symbolic and one color, from the Adwaita icon set where it has them.
- **Not drawn, suggested so nothing is left to guess:**
  - Follow the system's temperature unit. Show whole degrees, and a real minus sign below zero.
  - The forecast is read-only and does not change when another calendar day is selected.
  - With no data, no location or location turned off, hide both the top bar part and the tile. Never show an old temperature as current: hide it once it is more than 3 hours old.
  - Screen readers get the condition in words, such as "Partly cloudy, 7 degrees".
- **Why:** weather sits next to the date, and the days ahead sit under the calendar they belong to.
- **Level:** C
- **Risk:** medium. The look is simple; the work is in the weather source and location (see open question 5). The pane gets taller, so the scrolling rule in L-14 matters more on small screens.
- **Check:** try sun, rain, snow and fog, a temperature of −12° and one of 104°. No column overflows. Go offline and turn location off; both parts disappear without leaving a gap. Look at it at 100% and 167%.

### L-20 Smaller text in menus

- **Area:** type, apps and shell
- **Today:** menu items use the app's body size, 15px.
- **Becomes:** items are 13px and keyboard shortcuts 12px, in main menus, context menus and dropdown menus built as menus. Rows stay 32 high, and icons, padding, corners and colors stay.

  ```css
  popover.menu contents { font-size: 13px; }
  popover.menu accelerator { font-size: 12px; }
  ```

  Confirm both selectors against the installed GTK and libadwaita versions before shipping; they have not been tested. In the shell, the power menu and the open tile cards use the same 13px, with rows still 40 high (L-03).
- **Why:** menus step back from the window they open over, and match the dialog caption (L-18).
- **Level:** B in apps, C in the shell
- **Risk:** low to medium. Flatpak apps that do not load the Lux CSS keep 15px. A fixed size may also ignore the Large Text setting, so test that.
- **Check:** open the main menu and a context menu in Files, at 100% and 167%. Items are 13px, shortcuts 12px, rows 32 high. Turn on Large Text; if the text does not grow, use relative sizes that give 13 and 12px at the default setting.

### L-21 Thinner focus ring

- **Area:** controls, apps and shell
- **Today:** Adwaita's focus ring is 2px wide.
- **Becomes:** 1.5px, on buttons, switches, checkboxes, radio buttons, fields and sliders. Its color and when it appears stay. The shell uses the same width (L-07), the lock screen field included.

  ```css
  @media not (prefers-contrast: more) {
    *:focus-visible, *:focus-within { outline-width: 1.5px; }
  }
  ```

  This has not been tested. Confirm it against the installed GTK and libadwaita versions: it must not draw a ring where there was none, and rings drawn on an inner part, such as a checkbox or a slider knob, may need their own selector. High contrast mode keeps Adwaita's own width.
- **Why:** a lighter ring that suits the smaller controls.
- **Level:** B in apps, C in the shell
- **Risk:** medium. A thinner ring is harder to see. At 100% a 1.5px line may be drawn as 1 or 2px. Flatpak apps that do not load the Lux CSS keep 2px.
- **Check:** press Tab through Settings and a dialog at 100% and 167%. The ring is visible at every stop. Turn on high contrast; the ring gets stronger.

### L-22 Dark mode: near black with pastel accents

- **Area:** color, apps and shell
- **Today:** Adwaita's dark, built on `#222226`, and a light mode.
- **Becomes:** the one look Lux supports. The system reports dark: ship `org.gnome.desktop.interface color-scheme` set to `'prefer-dark'` as the default.

  **Apps.** Put this in the Lux CSS, always loaded:

  ```css
  @media (prefers-color-scheme: dark) {
    :root {
      /* pastel accents and status colors; the accent text turns white below, except in high contrast */
      --accent-bg-color: oklch(from @accent_bg_color 0.80 min(c, 0.09) h);
      --accent-fg-color: #0a0a0a;
      --destructive-bg-color: oklch(from @destructive_bg_color 0.80 min(c, 0.09) h);
      --destructive-fg-color: #0a0a0a;
      --success-bg-color: oklch(from @success_bg_color 0.80 min(c, 0.09) h);
      --success-fg-color: #0a0a0a;
      --warning-bg-color: oklch(from @warning_bg_color 0.80 min(c, 0.09) h);
      --warning-fg-color: #0a0a0a;
      --error-bg-color: oklch(from @error_bg_color 0.80 min(c, 0.09) h);
      --error-fg-color: #0a0a0a;

      /* black surfaces */
      --view-bg-color: #101010;
      --window-bg-color: #171717;
      --headerbar-bg-color: #171717;
      --sidebar-bg-color: #171717;
      --sidebar-backdrop-color: #131313;
      --secondary-sidebar-bg-color: #171717;
      --secondary-sidebar-backdrop-color: #131313;
      --popover-bg-color: #232323;
      --dialog-bg-color: #232323;
      --card-bg-color: rgb(255 255 255 / 3%);
      --thumbnail-bg-color: #2a2a2a;
      --overview-bg-color: #131313;
      --sidebar-border-color: rgb(255 255 255 / 14%);
      --secondary-sidebar-border-color: rgb(255 255 255 / 14%);
    }
  }
  @media (prefers-color-scheme: dark) and (not (prefers-contrast: more)) {
    window.csd, floating-sheet > sheet { outline-color: rgb(255 255 255 / 14%); }
    .boxed-list > row { border-bottom-color: transparent; }
    :root { --accent-fg-color: #ffffff; }
    popover > contents { box-shadow: 0 0 0 1px rgb(255 255 255 / 14%), 0 1px 5px 1px rgb(0 0 0 / 9%), 0 2px 14px 3px rgb(0 0 0 / 5%); }
  }
  ```

  The media queries stay on purpose. An app that forces light on its own then keeps Adwaita's plain light look, instead of getting black surfaces with dark text.

  All of these are neutral grays. They come from the earlier Hairline direction. Windows, sidebars and header bars share one color and are split by a line; menus and dialogs are one step lighter, and cards are only white at 3%. The outline of windows, menus and dialogs keeps their edges visible. Rows in list boxes have no lines between them; high contrast mode keeps them. Text on suggested buttons and the marks in checkboxes and radio buttons are white, to match the switch knob; high contrast mode keeps them dark. The marks are drawn bold, a tick about 2px thick and a 10px dot in the 20px control, because white is faint on the pastels. Compare Adwaita's own marks with the drawing first, and ship replacement symbolic icons only if they are clearly thinner or smaller. Confirm the row selector, and that buttons, checkboxes and radio buttons all take `--accent-fg-color`, against the installed libadwaita version; neither has been tested. libadwaita works out accent text, links, the focus ring and the tinted destructive button from the variables above, so they turn pastel too. App icons and folders keep their own colors.

  **Shell.** The colors are in "Shell colors" above. Everything drawn on an accent uses `--lux-on-accent`: icons and both text lines on a tile that is on, its divider, today's number and today's event dot.

  **See-through surfaces.** The panes, dock, launcher and the login screen's field and selected account are at 70%, so the wallpaper and windows behind show as soft color. App windows get the same effect in L-23. Menus and dialogs stay solid.

  This needs one step in the compositor. After the blur, and before the surface is drawn, limit the brightness of what is behind to 40%. Per pixel, in sRGB values from 0 to 1:

  ```glsl
  float m = max(c.r, max(c.g, c.b));
  c.rgb *= min(1.0, 0.4 / max(m, 0.001));
  ```

  Dark areas do not change; only bright ones are held back. If the compositor cannot do this or blur is off, use 92% for `--lux-surface` and the launcher. Do not ship 70% without the limit: over a white wallpaper faint text drops to about 3:1.
- **Why:** the darkest shade, `#101010`, sits only behind content. Windows are one step lighter, and menus and dialogs one more, so they still separate. Shadows barely show on it, so the edge lines do that work. Pastels carry the color without glare on black. In apps, button text, switch knobs, checks and radio dots on them are all white, chosen so the controls match. White on a pastel is only about 1.9:1, below the 4.5:1 text needs, so this is a known trade-off; high contrast mode goes back to dark. Tiles, today and launcher icons in the shell keep dark text and icons, at 10:1 or better. White text on `#101010` is 19.0:1, secondary text in apps is at least 4.7:1 (on a hovered menu item), and dim text in the shell is at least 4.6:1, on a pressed tile over a white wallpaper with the brightness limit on.
- **Level:** A for the app colors, B for three rules, the outline of windows and dialogs, the menu outline and the list row lines, C for the shell and launcher, D for the brightness limit.
- **Risk:** medium.
  - Flatpak apps that do not load the Lux CSS stay at Adwaita's `#222226` with the normal accent, so they stand out. Next to see-through windows (L-23) they also stay solid.
  - White button text on the pastels is about 1.9:1 and hard to read for some people. Only high contrast mode fixes it.
  - Apps that draw their own colors, such as terminals, editors and web pages, keep them.
  - The CSS has not been run. The `oklch(from …)` form is in current GTK source. Check the names against the installed versions.
- **Check:** open Files, Settings, a dialog and a menu. Pick each of the nine accents and look at a suggested button, a switch, a checkbox, a slider and a destructive dialog: the fill matches the table, and the button text, knobs, checks and dots on it are light. The destructive button keeps its pastel red text on a tint. With solid windows, sample `#101010` behind the files and `#171717` behind Settings. Put one window over another: the edge is visible on all four sides at 100% and 167%. Open both panes and the launcher over a black, then a white wallpaper, and over a white window: color shows through, and every line of text stays at 4.5:1 or more. Turn on high contrast: the window outline is Adwaita's stronger one, and text on the accent is dark.

### L-23 See-through app windows

- **Area:** color and depth, apps and compositor
- **Today:** app windows are solid.
- **Becomes:** windows get the same effect as the panes: 70% over blur, with the brightness limit from L-22. Menus, dialogs and everything drawn by a Flatpak app stay solid.

  Only the window itself carries the 70%. The layers on top add a light tint, because their transparency would otherwise add up to a different color in every place. Put this in its own file, for example `lux-glass.css`, loaded after the L-22 CSS:

  ```css
  @media (prefers-color-scheme: dark) and (not (prefers-contrast: more)) {
    :root {
      --window-bg-color: rgb(23 23 23 / 70%);
      --view-bg-color: rgb(0 0 0 / 30%);
      --headerbar-bg-color: transparent;
      --sidebar-bg-color: transparent;
      --sidebar-backdrop-color: rgb(0 0 0 / 17%);
      --secondary-sidebar-bg-color: transparent;
      --secondary-sidebar-backdrop-color: rgb(0 0 0 / 17%);
      --dim-opacity: 65%;
    }
  }
  ```

  Over black these give the solid shades from L-22. High contrast mode keeps solid windows.

  **Compositor.** Blur what is behind each see-through window and apply the brightness limit, as for the panes.
  - Clip the blur to the window's own geometry, not its surface: apps draw their shadow inside the surface. Corners are 15, and 0 when maximized or tiled.
  - Skip windows that declare themselves fully opaque. That covers Flatpak apps, video and most games.
  - If the blur or the limit is not available, do not load `lux-glass.css`. The windows then stay solid with the L-22 colors.
- **Why:** windows and shell become one material.
- **Level:** A for the colors, D for the blur
- **Risk:** high, the highest in this list.
  - **It has not been run.** Try it in Files and Settings before anything else.
  - **Overlapping parts of one window show through each other.** In narrow windows, a sidebar that slides over the content uses `--window-bg-color`, so the content shows behind it. The same can happen for a moment when a page slides to the next. If it does, give the sliding part the solid `#171717`. That is one more CSS rule (B).
  - **Cost.** Blur behind every window is redrawn whenever something under it moves. Check frame times and battery on the slowest supported machine.
  - Content placed inside another content area gets the 30% black twice, so it is a little darker.
  - Accent, text and focus colors do not change. Secondary text goes to 65%, which keeps it at 5.2:1 or more, on a hovered row over a white wallpaper.
- **Check:** open Files over Settings over a white, a black and a busy wallpaper, focused and unfocused. Text stays at 4.5:1 or more and no hard edge or square corner of blur is visible at 100% and 167%. Make Settings narrow and open its sidebar. Play a video behind a window. Turn on high contrast: windows are solid.

### L-24 Colored section icons in Settings and the launcher

- **Area:** icons, your patched GNOME Settings and Vicinae
- **Today:** Settings has plain white icons in its sidebar. Vicinae has light symbols on colored tiles.
- **Becomes:** in both, the symbol itself takes a pastel, with no tile behind it. The colors are fixed and do not follow the accent. The selected row stays gray.

  **Settings.** The icon stays 16px, symbolic and in the same place. In `row_data_new` in `shell/cc-panel-list.c`, right after `image` is created:

  ```c
  g_autofree gchar *icon_class = g_strconcat ("panel-icon-", id, NULL);
  gtk_widget_add_css_class (image, icon_class);
  ```

  Then in `shell/style.css`:

  ```css
  .panel-icon-network, .panel-icon-wifi, .panel-icon-wwan, .panel-icon-bluetooth,
  .panel-icon-online-accounts, .panel-icon-sharing { color: #97c1f7; }
  .panel-icon-mouse, .panel-icon-keyboard, .panel-icon-wacom { color: #74cde0; }
  .panel-icon-power, .panel-icon-wellbeing { color: #97ce9c; }
  .panel-icon-privacy { color: #e0b67b; }
  .panel-icon-applications, .panel-icon-search { color: #f0ab90; }
  .panel-icon-notifications { color: #f2a7a4; }
  .panel-icon-sound { color: #eca6c4; }
  .panel-icon-background, .panel-icon-display, .panel-icon-multitasking, .panel-icon-color { color: #d5ace5; }
  .panel-icon-system, .panel-icon-printers, .panel-icon-universal-access { color: #abc1d5; }
  ```

  Lux's own sections need a line each, with the id Lux gives them: Dock `#d5ace5`, Lock Screen `#e0b67b`, Screen Capture `#f2a7a4`. Sections that are not in the drawing (Wi-Fi, Displays, Privacy and others) have suggested colors. Sections of one kind share a color: blue connects, teal is input, purple is how things look.

  **Vicinae.** No setting or theme color removes the tiles, so this is a source patch. In `ImageURL::resolved()` in `src/server/src/ui/image/url.cpp`, replace the line that starts with `if (auto bg = backgroundTint())`:

  ```cpp
  if (auto bg = backgroundTint()) {
    auto const color = ThemeService::instance().theme().resolve(*bg);
    if (type() == ImageURLType::Builtin || type() == ImageURLType::Symbol) {
      out.setFill(color);
      out._bgTint.reset();
    } else {
      out.setBackgroundTint(color);
    }
  }
  ```

  The symbol then takes the color its tile had, from `colors.accents` in L-05. It also fills the space the tile had, so it gets larger. The drawing shows 18px in a 22px space; add a margin if it looks too big. App icons and icons that extensions bring themselves do not change.

  **Without the patch**, leave Vicinae as it is: tiles in its own medium tones with light symbols.
- **Why:** color makes a section quicker to find, and Settings and the launcher share one icon style.
- **Level:** C, a patch in both apps
- **Risk:** low for Settings, medium for Vicinae. The launcher was meant to take only a theme and settings, and this is a patch to carry through every Vicinae update. Neither patch has been compiled. Ask the Vicinae project for a "no tiles" setting; if it comes, drop the patch.
- **Check:** open Settings: every section has a color, also in search results and in a narrow window. Turn on high contrast and check that the icons are still clear. In the launcher, open the clipboard, power and file commands: no tiles, and the symbols are pastel. Symbols on a selected row stay clear.

## What stays as Adwaita

- Window corners at 15, cards at 12, buttons and fields at 9, menus at 15, checkboxes at 6.
- Header bars at your current 38px, with 30px buttons and round 22px window buttons on the right. The right side matches Flatpak apps and avoids a macOS look.
- How header bars and sidebars join, and centered titles.
- Buttons, sliders, checkboxes, switches apart from their size (L-16), list rows apart from their height and lines (L-17, L-22), fields, segmented buttons, menus apart from their text size (L-20), dialogs apart from their caption and button size (L-18) and progress bars, all apart from the width of the focus ring (L-21) and the colors in L-22. The destructive button stays tinted, not solid.
- Focused and unfocused windows of libadwaita apps.
- Adwaita Sans, the type sizes in apps apart from dialogs (L-18) and menus (L-20), and Adwaita symbolic icons everywhere except the Apps button (L-15). They stay one color, apart from the section icons in Settings (L-24).

## Considered and rejected

- **Frame and Hairline**, the other two directions. They need four and eight extra CSS rules, and Flatpak apps would stand out. Only the dark shades of Hairline are used (L-22), not its lines, corners or selection colors.
- **A stronger focus ring in apps.** Changing its color means a rule per widget (B). High contrast mode already strengthens it. Only its width changes (L-21).
- **A table of nine accent colors** written by Lux on every change. One line of CSS does the same.
- **The same plate behind every dock icon.** It settles the mixed styles, but it changes how the dock looks more than this direction should.
- **Evening out dock icon sizes.** The step 1 overview listed this. It needs measurements for each icon, for an effect few people would see.
- **Another font.** Inter, Geist, Google Sans, IBM Plex Sans and Source Sans 3 were compared on the desktop screen, and Adwaita Sans was kept. San Francisco was ruled out because Apple licenses it only for its own systems. *Changed on 2026-12-29: Geist after all (`docs/decisions.md`).*
- **Window buttons on the left.** Too close to macOS.
- **Other Apps icons:** nine dots, four tiles, a search glass and a light. Tiles and a dot was chosen.
- **Dark wallpaper scrims under the top bar.** The solid bar already exists and does the job.
- **Light mode and the first dark mode.** Deprecated, see the appendix.
- **The first near-black shades** (`#0a0a0a`, `#111111`, `#1a1a1a`). Replaced by the Hairline shades in L-22.

## Open questions

1. **What happens to the Light and Dark controls?** The "Dark Style" tile in the command center and the Light and Dark choice in Settings, Appearance, have nothing left to switch. Suggested: remove both. The drawings still show the tile, so do not remove it until this is decided.
2. **Does your app CSS load the way I assume?** L-16, L-17, L-18, L-20, L-21, L-22 and L-23 should go wherever your 38px header bar rule already lives, at user priority.
3. **Do you want the mixed app icons solved later?** Nothing here does that. The plates from Hairline are the way to do it later.
4. **Where do calendar events come from?** GNOME apps read them through Evolution Data Server. That is the natural source here too, but it is one more service for the shell to depend on. Until this is settled, build L-14 against sample data.
5. **Where does the weather come from?** GNOME's own weather library, libgweather, is the natural first choice. Decide too whether the location is automatic or a city picked in Settings, since automatic needs the user's permission. Until this is settled, build L-19 against sample data.

## Appendix: deprecated values

**Do not build anything in this part.** It records light mode and the first dark mode, so the old screens on the canvas can still be read.

### Deprecated: Apps (libadwaita)

"Unchanged" means Lux sets nothing. The value is listed so the shell can copy it.

| Name | Light | Dark | Used for |
|---|---|---|---|
| `--accent-bg-color` | lightness capped at 0.55 (L-01) | same | Suggested buttons, switches, checks, sliders |
| `--dim-opacity` | 75% (L-02) | 55%, unchanged | Secondary text |
| `--window-bg-color` | `#fafafb`, unchanged | `#222226`, unchanged | Window |
| `--view-bg-color` | `#ffffff`, unchanged | `#1d1d20`, unchanged | Content |
| `--headerbar-bg-color` | `#ffffff`, unchanged | `#2e2e32`, unchanged | Raised header bars |
| `--sidebar-bg-color` | `#ebebed`, unchanged | `#2e2e32`, unchanged | Sidebar |
| `--card-bg-color` | `#ffffff`, unchanged | `#ffffff` at 8%, unchanged | Cards, list boxes |
| `--popover-bg-color` | `#ffffff`, unchanged | `#36363a`, unchanged | Menus |
| `--dialog-bg-color` | `#fafafb`, unchanged | `#36363a`, unchanged | Dialogs |
| `--window-radius` | 15px, unchanged | 15px, unchanged | Windows |

### Deprecated: Shell colors

| Name | Light | Dark | Used for |
|---|---|---|---|
| `--lux-surface` | `#fafafb` at 92% | `#222226` at 92% | Panes, dock, launcher, over blur; login field and selected account |
| `--lux-line` | `#000006` at 8% | `#ffffff` at 10% | 1px edge of every surface |
| `--lux-tile` | `#000006` at 7% | `#ffffff` at 8% | Tiles, notifications, event cards, pane buttons, the arrow button in the login field |
| `--lux-tile-hover` | `#000006` at 11% | `#ffffff` at 12% | The same shapes on hover |
| `--lux-tile-active` | `#000006` at 18% | `#ffffff` at 20% | The same shapes when pressed |
| `--lux-text` | `#000006` at 80% | `#ffffff` | Text and icons |
| `--lux-text-dim` | `#000006` at 60% | `#ffffff` at 65% | Second lines, weekdays, other months |
| `--lux-accent` | capped accent, blue is `#1e70ce` | same | Tiles that are on, volume, today, event dots |
| `--lux-on-accent` | `#ffffff` | `#ffffff` | Both text lines on an accent tile |
| `--lux-on-wallpaper` | `#000006` over bright | `#ffffff` over dark | Top bar; follows the wallpaper, not the theme |
| `--lux-on-veil` | `#000006` | `#ffffff` | Text and icons on the login screen, over the dimmed wallpaper (L-09) |
| `--lux-focus` | accent text color, blue is `#0461be` | blue is `#81d0ff` | 1.5px solid focus ring |

### Deprecated: The nine accents after the cap

| Accent | Adwaita | White text on it | Lux | White text on it |
|---|---|---|---|---|
| Blue | `#3584e4` | 3.8 | `#1e70ce` | 4.9 |
| Teal | `#2190a4` | 3.8 | `#008094` | 4.6 |
| Green | `#3a944a` | 3.8 | `#2a863d` | 4.6 |
| Yellow | `#c88800` | 3.0 | `#a06200` | 5.0 |
| Orange | `#ed5b00` | 3.4 | `#c83700` | 5.3 |
| Red | `#e62d42` | 4.4 | `#d30c32` | 5.4 |
| Pink | `#d56199` | 3.5 | `#b3427b` | 5.3 |
| Purple | `#9141ac` | 5.9 | `#9141ac` | 5.9 |
| Slate | `#6f8396` | 3.9 | `#607487` | 4.8 |

### Deprecated: rules and themes

The accent cap (old L-01):

```css
:root { --accent-bg-color: oklab(from @accent_bg_color min(l, 0.55) a b); }
```

Secondary text (old L-02):

```css
:root { --dim-opacity: 75%; }
@media (prefers-color-scheme: dark) { :root { --dim-opacity: 55%; } }
@media (prefers-contrast: more) { :root { --dim-opacity: 90%; } }
```

Launcher themes (old L-05), used at 92% opacity:

`lux-light.toml`:

```toml
[meta]
name = "Lux Light"
description = "Lux shell colors, light"
variant = "light"
inherits = "libadwaita-light"

[colors.core]
accent = "#1e70ce"
foreground = "#323237"
secondary_background = "#ececed"
border = "#e6e6e7"

[colors.main_window]
border = "#e6e6e7"
footer = { background = "#ececed" }

[colors.shortcut]
border = "#e6e6e7"

[colors.text]
muted = "#646468"
placeholder = "#646468"

[colors.list.item.selection]
background = "#e6e6e7"
secondary_foreground = "#646468"
```

`lux-dark.toml` has the same keys, with `variant = "dark"` and `inherits = "libadwaita-dark"`:

| Key | Dark value |
|---|---|
| `colors.core.accent` | `#1e70ce` |
| `colors.core.foreground` | `#ffffff` |
| `colors.core.secondary_background`, footer background | `#313135` |
| all three borders | `#38383c` |
| `muted`, `placeholder`, selection `secondary_foreground` | `#b2b2b3` |
| selection `background` | `#38383c` |

Other old values:

- Solid top bar (L-06): `#fafafb` with `#323237` text in light, `#222226` with `#ffffff` text in dark.
- Login screen in light (L-09): white over the wallpaper at `max(0.20, 1 - 0.535 / (1 - lo))`, where `lo` is the 2nd percentile. The drawing uses 24%.
