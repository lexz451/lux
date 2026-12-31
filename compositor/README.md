# compositor

Wayfire, built for Lux, and Lux's own Wayfire plugins.

- `build.sh`: builds the Wayfire release pinned at its top (now 0.11.0) and
  the plugins below into `build/prefix/`, in the `lux-dev` toolbox, against
  Fedora's wlroots. Never installs to `/usr`. The binaries find their
  libraries relative to themselves, so the prefix can be copied anywhere:
  `session/install-dev.sh` puts it in `luxdev`'s `~/.local/lib/lux-compositor`.
  The image builds it for `/usr/lib/lux-compositor` (`LUX_COMPOSITOR_PREFIX`).
  It starts over by itself when it or a patch changes, and with `--clean`.
- `patches/`: fixes for Wayfire that the release doesn't have yet. **Only commits
  that Wayfire has merged,** as GitHub gives them (`COMMIT.patch`), so each one goes
  away with the next release: the build stops at a patch that is in it already, or
  that fits only nearly. Delete it then, and with the last one the lines in
  `build.sh` that apply them.
  - `0001`: blur on a screen turned sideways (Wayfire's #3171).
- `plugins/`: Lux's plugins, C++17 against Wayfire's plugin API, built with
  Meson. Rebuilt by `build.sh` and by `dev/reload.sh`; a running Wayfire
  keeps the old build, so open a new nested session to see changes.

## lux-decoration

Title bars for windows that ask the compositor for one (foot, many Qt and
X11 apps), drawn like a libadwaita header bar: background and shade line,
centered bold title, circular window controls with the icon theme's symbols, rounded
top corners and libadwaita's window shadow, with a light line inside the edge
(white at 14%, as in the generated gtk.css). There's only a dark style. Maximized and tiled windows lose
the corners and shadow, as in libadwaita. Apps that draw their own title bars
(GTK, libadwaita, browsers) are left alone.

- Mouse: drag the title bar to move, double-click it to maximize, drag just
  outside a window's edge to resize.
- Options (`[lux-decoration]` in `wayfire.ini`): `titlebar_height`, `radius`,
  `font`, `button_layout` (GTK's syntax, e.g. `:minimize,maximize,close`),
  the four colors (`dark_bg`, `dark_backdrop`, `dark_fg`, `dark_shade`), and
  `ignore_views`. `theme/generate.py` writes sizes and colors from
  `theme/palette.toml`; the defaults in `lux-decoration.xml` are the same.
- `draw.cpp` does all the drawing in Cairo and Pango, with no Wayfire types;
  `lux-decoration.cpp` is the Wayfire side (scene node, input, options),
  started from Wayfire's own decoration plugin (MIT).
- `preview.cpp` composes windows the way the plugin draws them, focused and
  unfocused, at scale 1 and 2. It's the plugin's test:

  ```sh
  toolbox run -c lux-dev meson test -C compositor/build/plugins
  toolbox run -c lux-dev compositor/build/plugins/lux-decoration/lux-decoration-preview OUT_DIR
  ```

A new title redraws only the middle of the bar, where titles go, and nothing when it's the text
already there: terminals change theirs many times a second.

Everything is placed on whole pixels of the screen, at fractional scales too:
Wayfire rounds each rectangle by itself, which left one-pixel steps and seams
between the parts.

Not done yet: the title bar's right-click window menu and keyboard focus rings.

## lux-capture

Gives `lux-capture` (`shell/src/capture/`) a picture of one window, over
Wayfire's IPC: `lux-capture/view` with the window's `id` and a new `file` to
write. The window comes alone, whatever covers it, with its title bar, its
shadow and transparent corners, at its screen's scale. The file holds raw
BGRA pixels, premultiplied; the reply has their size and where the window
itself is, without the shadow. Wayfire 0.11 offers other programs only whole
screens. No options.

It also offers `ext-foreign-toplevel-image-capture-source-v1`, for sharing and
recording one window (`window-source.hpp` says what is in the picture). Wayfire's
`ext-toplevel` plugin has to be on: it lists the windows. `lux-capture/identifier`
gives a window's name in that list by its `id` in Wayfire's IPC.

`lux-capture/watch` and `lux-capture/end` are for the sign in the panel: which
programs capture, over any protocol, and ending one (`capture-watch.hpp`).

## lux-move

Keeps windows below the panel while they're dragged: their top edge stops at
the panel's bottom edge. The pointer goes on, and reaching the panel with it
maximizes the window (Wayfire's own snapping, measured from the same edge).
It corrects the motions of the drag helper Wayfire's plugins share, so the
move plugin itself is stock. It also keeps the dragged window behind the panel
and the dock, where the helper would draw it in front of everything. No
options.

## lux-mac-keys

Shortcuts as on a Mac, for the app that has the focus. Super (Cmd) is sent as what the app knows:
Ctrl in most, Ctrl+Shift in terminals, so that Ctrl+C still interrupts there. `rules.cpp` has the
tables, by kind of app, after Toshy; `test.cpp` tests them. Not taken over from Toshy: Enter to rename in
Files, and Option for special characters. On keyboards that aren't Apple's it swaps Alt and Super,
so that Cmd is next to the space bar. Keychron's aren't swapped either: they have a Mac/Windows switch of
their own, which belongs on Mac. `lux-mac-keys/enabled` turns it off; `lux-bridge` sets it
from `~/.config/lux/keyboard.ini`, along with the shortcuts Lux had before.

**The end of a drag:** during a drag wlroots passes no keys on, but the app it began in keeps the keyboard.
At the end Wayfire gives the keyboard to the app again, which wlroots leaves out, as the app has it already. So a key
let go during the drag stayed down for that app, and one pressed during it went up without having gone down. That
is in Wayfire 0.11 and wlroots 0.20 without this plugin too. The plugin takes the keyboard away first when any key is or was
held, so the app gets the list of keys as they are now: with the Mac shortcuts on and off. `dev/bench/keys.py`
tests it, and the same for a change of an option while a key is held. This can go once `--without` passes there too.

## lux-menu-paste

Paste in an app's menu pastes. GTK apps close the menu first and ask for what was copied right after;
by then wlroots had taken it back, because the keyboard went from the menu to the window, and nothing
was pasted. The plugin keeps it there for a second. `dev/bench/paste.py` tests it. It can go once wlroots
leaves the clipboard alone when the keyboard stays with the same app. No options.

## lux-minimize

Windows shrink into their app's icon in the dock when they're minimized, and grow
out of it. The dock tells where its icons rest, over Wayfire's IPC (`lux-minimize/targets`),
and the plugin sets that as each window's minimize hint, which Wayfire's `zoom`
animation goes to. Windows it knows nothing about go to the middle of the bottom edge. No
options.

## lux-displays

Gives every screen the user's settings from `~/.config/lux/displays.ini`
(`session/README.md` explains the file): scale, mode, place, turned, off, or the
picture of another screen. Without a scale there, it gets one that suits its size
and resolution, where Wayfire's would be 1. It acts before the first frame at
login and in the same step in which Wayfire adds a screen that's plugged in, so
nothing jumps.

- `scale.cpp` chooses, as Mutter does: as large as on an unscaled screen with
  100 dots per inch, or 135 under 20 inches (laptops), rounded to a scale from
  1 to 4 that gives whole logical pixels. 1 for screens that don't tell a
  believable size (projectors, some TVs, virtual ones) and for those with
  fewer than 1200 lines, such as 1080p. No Wayfire types in it; `test.cpp`
  tests it with real screens' sizes, as part of `meson test`.
- `settings.cpp` reads the file, and holds the rules for all screens together:
  one is always lit, none are apart, and whose picture each one shows. Tested in
  the same way.
- **Mirroring** is Wayfire's own. `mirror = eDP-1` in a screen's section, or the
  other monitor's name, gives it that screen's picture; `mirror = none` its own. Of
  its other settings only `off` and `mode` count then. Without a mode it gets the
  largest one in the shape of the picture, because Wayfire stretches it to the whole
  screen.
  - A screen has its own picture again while the other one is unplugged, off, under a
    closed lid or turned (Wayfire would copy it turned), and when screens name
    themselves or each other in a circle: the first of them by connector breaks it.
    Of a chain, all show the last one's.
  - The mirrored screen's pointer is drawn into its picture, so that the others show
    it. The others go dark and light up with it, as when locked. Programs don't see
    them as screens.
  - If the other one is unplugged while all are dark, the screen lights up.
  - Night light doesn't reach a screen that shows another's picture: Wayfire sets
    those colors only for screens with their own. Read in its source, not seen on a
    real monitor.
  - In a nested session, closing the window of the mirrored screen freezes Wayfire:
    wlroots waits there for an answer from the desktop around it. To try unplugging,
    run Wayfire with `WLR_BACKENDS=headless`, and add and remove screens over its IPC
    (`wayfire/create-headless-output`, `wayfire/destroy-headless-output`).
- For the Displays page, by way of `lux-bridge`, it adds `lux-displays/list`, `try`,
  `keep` and `reload` to Wayfire's IPC. `try` takes the file's words, also
  `"mirror"`, and refuses a picture the screen can't show. In `list`, `"mirror"` is the
  connector of the screen whose picture it shows, `""` for its own; `x` and `y` are
  then that screen's. The clock that brings the old settings back
  is here, so they come back also if Settings or `lux-bridge` ends.
- Wayfire's log has a line for each screen it changes, with its connector and
  size.
- A nested Wayfire's window has no physical size, so it stays at 1.

## lux-glass

What's behind see-through surfaces: blurred, and never brighter than 40%, so that
white text can be read over any picture. A surface of `#171717` at 70% is `#2f2f2f`
over pure white, at scales 1 and 1.67.

- **The blur is Wayfire's** (`libwayfire-blur-base`), with all settings of `[blur]`. So are
  the surfaces: those in `blur_by_default`. Keep `blur` in the list of plugins, before
  `lux-glass`: this one takes the surfaces over from it, and without this one they keep
  Wayfire's blur, without the limit. Taken off the list while Wayfire runs, open surfaces
  have no blur until they open again.
- **Only where the glass is.** The dock's window is as wide as the screen and a pane's covers
  all of it, but the blur costs only as much as what people see of them. Programs say where
  with `ext-background-effect-v1` (`background-effect.cpp`), in the same commit as the picture,
  so it follows every animation. GTK 4.24 does it for whatever has `backdrop-filter` in CSS
  with `blur(10px)` or more (`--lux-glass` in `shell/src/surface.rs`), and Vicinae for its
  window. **A new see-through surface needs `backdrop-filter: var(--lux-glass)`, or it gets no
  blur.** GTK then blurs its own empty background there too. That's little for one surface, but it multiplies with
  several in one window: the notifications name all of theirs at once instead (`shell/src/notifications/glass.rs`). 20 px around it are drawn too, for shadows and what GTK doesn't count
  (`GLASS_EDGE`). A program that doesn't know the protocol gets it on its whole surface.
- **Loaded once, it stays in memory** (`nodelete`): programs keep objects of the protocol
  after the plugin is unloaded.
- **App windows** only with `[lux-glass] windows = true` (off by default). Only inside the
  window's edges, not under the shadow a program draws around itself: corners of 15, none
  when maximized, tiled or fullscreen, none at the bottom under Lux's own title bars.
- **Windows that say they're opaque are left out** and cost nothing. Programs can only name
  rectangles, and GTK leaves out 15 px at the left and right for its round corners, so up to
  16 px at each edge may be missing.
- **Is the limit there?** `lux-glass/state` in Wayfire's IPC replies
  `{"limit": true, "windows": false}`. `limit` is true only when the renderer is GLES and the
  shaders compiled; `windows` when app windows have it too. `lux-glass/watch` replies the
  same, and sends it again at each change; `false` for both when the plugin is unloaded.
  Surfaces may be 70% only with `limit`, else 92%.
- **The blurred picture is kept** until something behind the surface changes (`scene_watcher_t`), so a
  window that scrolls costs about as much as a solid one. For the shell's surfaces it's a picture of the
  glass only, and only what changes near the glass counts. If a blur ever looks out of date, try
  `[lux-glass] keep = false`: with that it's blurred at every change.
- **A window captured by itself** has nothing behind it: its picture is see-through.
- **Cost**, headless on an M2 at 2880x1800, with a moving picture over the whole screen
  behind three windows of 1000x600 at scale 2: 8.2 ms for a frame, 4.5 without glass, 14 with
  Wayfire's blur on the same windows. Wayfire's process took 46% of a core, at 122 frames a
  second. Nothing is drawn again while nothing moves. Battery isn't measured. For the panel, the
  dock, banners and a pane: `dev/bench.sh`.
- **A bug in Wayfire's blur, avoided here:** a surface that reaches the right or bottom edge of
  the screen could get a purple tint along its other edge, depending on its size
  (`prepare()` in `lux-glass.cpp` says why). Without this plugin the tint is still there.
  Wayfire has fixed it since 0.11 (#3114): with that release `prepare()` can go, and Wayfire's
  own `prepare_blur()` do.
- **At a new release:** `lux-glass.cpp` follows `plugins/blur/blur.cpp` and the last step of
  `blur-base.cpp`, has its own copy of `prepare_blur()`, and uses protected members of
  `wf_blur_base`. It finds Wayfire's own
  blur on a surface by the name of a class (`WAYFIRES_BLUR`): if that changes, surfaces are
  blurred twice. `scene_watcher_t` knows the nodes that only hold others (`only_holds()`): a new
  kind counts as one part, which is safe but may blur more often.

## lux-input-method

What Wayfire's own `input-method-v1` plugin lacks for IBus, which types Chinese,
Japanese and Korean. Neither is in `wayfire.ini`'s list: they're loaded while
Wayfire runs, only for who has an input method, and stay until the end of the
session, also when they're taken off the list. The order doesn't matter.

- **Passwords.** Wayfire tells the input method that a field is in use, but what
  kind of field only when the program says something more. The first letter of a
  password was composed as text by then, and lost. The plugin announces the
  program's last word (the text input's `commit`) once more right after it enables
  the field, so the kind arrives before any key. Also when IBus starts again while a
  field is in use.
- **X11 programs.** IBus shows its candidates for them in a window of its own, which
  would take the keyboard. The plugin gives that window (app ID `ibus-ui-gtk3`, without
  a parent) no view, only its picture above the others: it's not in the dock or the
  overview, and has no title bar, animation or focus. It's at the bottom center of the
  window that's typed in, because X11 programs tell nobody on Wayland where their
  text cursor is.

It relies on Wayfire 0.11: that `input-method-v1` listens to a text input's `commit`
and sends the kind of field then (`handle_text_input_v3_commit`), that it hears of a
new text input before this plugin does, and on `view_pre_map_signal`. **At a new
release,** load `input-method-v1` alone, turn on pinyin and type a password as soon as
its field has the focus. If all of it arrives, ten times in GTK 3, GTK 4 and a
browser, the first part isn't needed anymore. Then do the same with this plugin, and
type pinyin in an X11 program.

## lux-shortcuts

Tells Settings which keys were pressed, to set a shortcut with them: Wayfire takes
keys that are one already, so Settings can't see them. It adds
`lux-shortcuts/record` to Wayfire's IPC.

- The next key that isn't a modifier goes nowhere but to the program that asked. No
  shortcut is turned off for it, so none can stay off.
- Locking, leaving the session, Ctrl+Alt+F1 to F12, and the volume, brightness,
  media and power keys aren't taken, and work meanwhile.
- One recording at a time, for the program that has the keyboard. It ends with the
  key, when the focus goes elsewhere (the lock screen takes it too), when the
  program closes its connection or crashes, or after 10 seconds.

## lux-switcher

Cmd+Tab and Cmd+Shift+Tab (Alt+Tab without the Mac shortcuts). A short press goes to the last app at once. Held for
150 ms (`delay`), or at the second Tab, cards with previews show; letting go chooses. Arrows and the mouse choose
too, Escape or a click beside them cancels.

- **One card for each app** (`apps`) with the Mac shortcuts, going to its window used last, and one for each window without
  them. `lux-bridge` sets it, with the shortcuts. Windows of other workspaces and screens and minimized ones (paler) are there too.
- **Solid**, or see-through over blur (`see_through`, also from `lux-bridge`) with see-through app windows. The
  blur is `lux-glass`'s: any plugin can ask it for one with the signal in `lux-glass/glass-signal.hpp`. It's read when the cards open.
- **Icons and names come from the dock**, over IPC (`lux-switcher/app`): the compositor reads no icon files. Without the dock
  there are titles and no icons. When an app or a window comes or goes, it asks which apps are known (`lux-switcher/state`), and
  tells the rest: all of them after the plugin was loaded anew. Windows without an app ID get a card each.
- **The app keeps the keyboard until the cards show**, so a short press doesn't make its window look inactive.
- **It doesn't open** on the lock screen, while a window is dragged or in the overview. It does while a workspace slides in, or a
  quick second press would get lost. While something is dragged from an app, a file for example, a short press works and
  the cards stay away: the app would take their grab for the end of the drag.
- **Going to another screen**, with a click for example, closes the cards, and the focus stays there.
- **Pictures** are taken again once a second, one card at a time: twelve at once took 22 ms of the GPU, longer than a frame.
  When a card comes or goes, the others keep theirs until their turn, which goes on where it was.
- **The keys** are still those of Wayfire's own switcher (`switcher/next_view`, `prev_view`), so the Shortcuts page and changed keys
  stay as they were. **The way back:** `switcher` in place of `lux-switcher` in the list of plugins.
- **Tests:** `test.cpp` for the layout, `dev/bench/switcher.py` for the rest.

## lux-unlock

After unlocking, the lock screen fades out in 250 ms instead of vanishing. Locking and
unlocking stay Wayfire's own (`session-lock`); this only puts the lock screen's last
picture on top once a screen is unlocked. Put `lux-unlock` in the list of plugins.

- **The desktop never shows earlier through it.** The picture starts only when the locker's
  surface goes away on a screen that Wayfire has already unlocked (`is_inhibited()`, which
  only `session-lock` sets). When the locker crashes or a screen is unplugged, that mark is
  still there, so there's no picture and no fade.
- **A black cover while locked**, under all of the lock screen, from the moment Wayfire has
  locked the screen, for as long as that lasts. Without it Wayfire 0.11 leaves the desktop
  visible until the locker has drawn: at each lock, though it has already told the locker that
  the screen is locked (`session/lux-lock` lets the computer sleep on that), and again when a
  new locker takes over from a crashed one. With a quick locker locking is black for a frame,
  with a slow one for longer.
- Input goes to the desktop from the moment of unlocking, also during the fade. Locking again
  during the fade ends it with the next frame.
- One option, `[lux-unlock] duration` (`250ms cubic-bezier 0.25 0.46 0.45 0.94`). For no fade
  set only the length: `0ms cubic-bezier 0.25 0.46 0.45 0.94`. Wayfire 0.11 ignores a plain
  `0ms`.
- **At a new release:** check in `session-lock.cpp` that `set_inhibited(false)` still comes only
  with the locker's unlock request and before its surfaces go, and in wlroots that a lock
  surface's `destroy` event does.

## lux-x11-drop

Files dragged from a Wayland program, such as Files, arrive in Wine programs. After a drop on an X11 window wlroots also sends
XdndLeave, which should only come without one. Most programs have taken the drop by then. The Wine of the COPR
`patrickl/wine-staging-dev` takes it a moment later since 12.0, and has forgotten the files by then. The plugin keeps
that one message from arriving. No options.

- **How:** while wlroots sends it, the window has a number no window has, so the X server throws it away. wlroots' own state
  goes on as before. Taking wlroots off the signal would be simpler, but it then crashes when a program closes on a drop.
- `dev/bench/x11-drop.py` tests it. It can go once `--without` passes there too, with a new wlroots.
- **At a new release** of wlroots: look at `seat_handle_drag_focus` in `xwayland/selection/dnd.c`.

## lux-x11-menus

Closes the menus that Wine and other X11 programs open from a tray icon (`apps/build-xembsni.sh`), at Escape or a click elsewhere.
X11 programs don't hear of either while none of their windows has the keyboard, so the menu would stay.

- The menu gets a click just outside of it, sent to its window alone. Nothing else hears of it, and what was clicked gets its own click.
- Sending it needs a connection to Xwayland of its own, in a thread: Wayfire must never wait for Xwayland, which may be waiting for it.
- Windows that say they're a tooltip, notification or splash screen are left alone, and programs with the keyboard in one of their windows.
- `dev/bench/x11-tray.py` tests it. It can go when Wine gives its icons to the panel itself
  ([bug 53572](https://bugs.winehq.org/show_bug.cgi?id=53572)).

## lux-x11-paste

What was copied in another program can be pasted into Wine programs. Wine asks what there is only
once, when it's told of a copy. Another program has the keyboard then, and wlroots answers X11 programs
only while one of them has it, so Wine got nothing, for good. The plugin tells X11 programs again
each time the keyboard comes to one of them from elsewhere. It reads nothing itself. No options.

- **Who may read what is as before:** wlroots still refuses while no X11 window has the keyboard.
- **Clipboard histories don't hear of it.** wlroots has one signal for them and for X11; the plugin takes
  them off it meanwhile. Otherwise Vicinae would read everything copied again at each change to an X11
  window. A clipboard history that is an X11 program itself does hear of it.
- **What was copied in an X11 program** isn't announced again: Wine keeps what is its own.
- `dev/bench/x11-paste.py` tests it. It can go once `--without` passes there too, with a new wlroots or Wine.
- **At a new release** of wlroots: it uses private members of its clipboard protocols
  (`seat_set_selection`). If they change, it doesn't build.

## lux-curtain

From the login screen to the desktop without a gap. The login screen's picture, the
user's or Lux's, darkened as there, is each screen's first frame and covers everything until the
wallpaper, the panel and the dock are drawn on every screen. Then it fades out in
250 ms, or goes at once with animations off, and frees the picture.

- It isn't in `wayfire.ini`'s list of plugins. Wayfire turns its screens on,
  black, before it loads those. So this one is loaded as Wayfire's config
  backend (`WAYFIRE_DEFAULT_CONFIG_BACKEND`), which comes before the screens, and
  passes everything on to Wayfire's own backend. `session/lux-session` sets it up;
  nested, there is none.
- **Only when Wayfire starts.** A crashed panel or dock doesn't bring it back,
  and a screen plugged in meanwhile gets none.
- **When it goes:** once `lux-background`, `lux-panel` and `lux-dock` have a window
  on each screen (each shows its window only when it's drawn). 1 second after the last
  one that came, when another is missing. 4 seconds after Wayfire's start, fade
  included, whatever happens.
- It takes no input, so keys and clicks reach what's below. The lock screen
  is above it and ends it. Apps that open at login appear with the fade.
- Without a readable picture it's a plain dark color.
