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
centered bold title, circular window controls with Adwaita's icons, rounded
top corners and libadwaita's window shadow, with its light line inside the edge in
dark style. Maximized and tiled windows lose
the corners and shadow, as in libadwaita. Apps that draw their own title bars
(GTK, libadwaita, browsers) are left alone.

- Mouse: drag the title bar to move, double-click it to maximize, drag just
  outside a window's edge to resize.
- Options (`[lux-decoration]` in `wayfire.ini`): `titlebar_height`, `radius`,
  `font`, `button_layout` (GTK's syntax, e.g. `:minimize,maximize,close`),
  `color_scheme` (`light` or `dark`), the four colors of each scheme
  (`light_bg`, `light_backdrop`, `light_fg`, `light_shade`, and `dark_*`), and
  `ignore_views`. `theme/generate.py` writes them from `theme/palette.toml`;
  the defaults in `lux-decoration.xml` are libadwaita's. The shell's dark
  style tile sets `color_scheme` over Wayfire's IPC.
- `draw.cpp` does all the drawing in Cairo and Pango, with no Wayfire types;
  `lux-decoration.cpp` is the Wayfire side (scene node, input, options),
  started from Wayfire's own decoration plugin (MIT).
- `preview.cpp` composes windows the way the plugin draws them, focused and
  unfocused, light and dark, at scale 1 and 2. It's the plugin's test:

  ```sh
  toolbox run -c lux-dev meson test -C compositor/build/plugins
  toolbox run -c lux-dev compositor/build/plugins/lux-decoration/lux-decoration-preview OUT_DIR
  ```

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
