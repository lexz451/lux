#!/bin/sh
# Install the current build of Lux into the luxdev test user's home, plus the
# "Lux (dev)" session file for the login screen. Run from the repo root:
#
#   sudo session/install-dev.sh
#
# Build first: lux-shell in the lux-dev toolbox, the theme and the compositor
# (see CLAUDE.md). Safe to rerun after every rebuild.
set -eu

user=luxdev
home=/home/$user
shell_bin=shell/target/debug/lux-shell
dock_bin=shell/target/debug/lux-dock
notifications_bin=shell/target/debug/lux-notifications
capture_bin=shell/target/debug/lux-capture
bridge_bin=shell/target/debug/lux-bridge
polkit_bin=shell/target/debug/lux-polkit
locker_bin=shell/target/debug/lux-locker
weather_bin=shell/target/debug/lux-weather
events_bin=shell/target/debug/lux-events
welcome_bin=shell/target/debug/lux-welcome
tiles_bin=shell/target/debug/lux-tiles
apps=apps/build/prefix
theme=theme/build
compositor=compositor/build/prefix

if [ "$(id -u)" -ne 0 ]; then
    echo "run with sudo: sudo $0" >&2
    exit 1
fi
if ! id "$user" >/dev/null 2>&1; then
    echo "no user $user: create it with: sudo useradd -m $user && sudo passwd $user" >&2
    exit 1
fi
for f in "$shell_bin" "$dock_bin" "$notifications_bin" "$capture_bin" "$bridge_bin" "$polkit_bin" "$locker_bin" "$weather_bin" "$events_bin" "$welcome_bin" "$tiles_bin" "$theme/gtk-4.0/gtk.css" "$theme/gtk-4.0/gtk-see-through.css" "$theme/wayfire/lux-decoration.ini" \
    "$theme/gschema/22_lux-fonts.gschema.override" "$theme/fontconfig/50-lux-fonts.conf" "$theme/gschema/23_lux-icons.gschema.override" \
    "$theme/vicinae/lux.json" "$theme/gtklock/dark.css" "$theme/accents/blue/color" \
    "$compositor/bin/wayfire"; do
    if [ ! -e "$f" ]; then
        echo "missing $f: build the shell, the theme and the compositor first (see CLAUDE.md)" >&2
        exit 1
    fi
done

# Unless the palette names another icon theme.
if grep -q '^theme = "Tiles"' theme/palette.toml && [ ! -e "$theme/icons/Tiles/index.theme" ]; then
    echo "missing $theme/icons/Tiles: make the symbols first, with theme/build-symbols.sh" >&2
    exit 1
fi

as_user() { install -o "$user" -g "$user" "$@"; }

# The palette's fonts, when the system has them all. Without them the defaults stay
# GNOME's, and what names them falls back on its own.
fonts=true
for kind in sans serif mono; do
    font=$(sed -n "s/^$kind = \"\(.*\)\"/\1/p" theme/palette.toml)
    [ -n "$(fc-list "$font" family)" ] || { echo "the font $font isn't installed" >&2; fonts=false; }
done
$fonts || echo "so the fonts stay as they were: sudo dnf install vercel-geist-vf-fonts vercel-geist-mono-vf-fonts vercel-geist-serif-vf-fonts, then run this again" >&2

# The apps on trial from the last time: out first, so that none stays which isn't
# built any more. As luxdev, whose folder it is.
trial_list=$home/.local/share/lux/apps-on-trial
if [ -e "$trial_list" ]; then
    # shellcheck disable=SC2016
    runuser -u "$user" -- sh -c 'cd "$1/.local" && xargs -d "\n" rm -f -- < "$2" && rm "$2"' sh "$home" "$trial_list"
fi

# Parents first: install -d gives the owner only to the last folder of each
# path, and would leave ~/.config and ~/.local owned by root.
as_user -d "$home/.config" "$home/.local" "$home/.local/share"
as_user -d "$home/.local/bin" "$home/.config/gtk-4.0" "$home/.config/lux"
as_user -m 755 "$shell_bin" "$home/.local/bin/lux-shell"
as_user -m 755 "$dock_bin" "$home/.local/bin/lux-dock"
as_user -m 755 "$notifications_bin" "$home/.local/bin/lux-notifications"
as_user -m 755 "$capture_bin" "$home/.local/bin/lux-capture"
as_user -m 755 "$bridge_bin" "$home/.local/bin/lux-bridge"
as_user -m 755 "$polkit_bin" "$home/.local/bin/lux-polkit"
as_user -m 755 "$locker_bin" "$home/.local/bin/lux-locker"
as_user -m 755 "$weather_bin" "$home/.local/bin/lux-weather"
as_user -m 755 "$events_bin" "$home/.local/bin/lux-events"
as_user -m 755 "$welcome_bin" "$home/.local/bin/lux-welcome"
as_user -m 755 "$tiles_bin" "$home/.local/bin/lux-tiles"
# The icons for what Adwaita has none for, if apps/build-icons.sh got them. As luxdev,
# whose folder it is. A MoreWaita of the user's own stays: it has no .lux in it.
icons=$home/.local/share/icons
if [ ! -e "$apps/share/icons/MoreWaita/.lux" ]; then
    echo "no MoreWaita: get it with apps/build-icons.sh for more apps' icons" >&2
elif [ -e "$icons/MoreWaita" ] && [ ! -e "$icons/MoreWaita/.lux" ]; then
    echo "left alone: $icons/MoreWaita isn't from here" >&2
else
    as_user -d "$icons"
    # shellcheck disable=SC2016
    tar -c -C "$apps/share/icons" MoreWaita |
        runuser -u "$user" -- sh -c 'cd "$1" && rm -rf MoreWaita && tar -x' sh "$icons"
fi
# The symbols, folders and files, beside the tiles that lux-tiles makes in the same folder,
# with its link to the accent color's folders. Only what
# theme/build-symbols.sh made is replaced, and nothing in a theme that isn't from here.
if ! grep -q '^theme = "Tiles"' theme/palette.toml; then
    : # Another icon theme: lux-tiles takes the folder away at login.
elif [ -e "$icons/Tiles/index.theme" ] && ! grep -q '^# Made by lux-tiles' "$icons/Tiles/index.theme"; then
    echo "left alone: $icons/Tiles isn't from here" >&2
else
    as_user -d "$icons"
    # The index last: with it the folder is ours.
    # shellcheck disable=SC2016
    tar -c -C "$theme/icons/Tiles" symbolic files accents colored index.theme |
        runuser -u "$user" -- sh -c 'mkdir -p "${1:?}/Tiles" && cd "${1:?}/Tiles" && rm -rf symbolic files accents colored base adwaita && tar -x' sh "$icons"
fi
# lux-capture's editor, if apps/build-satty.sh built it: without it,
# screenshots open in the default image viewer.
if [ -e "$apps/bin/satty" ]; then
    as_user -m 755 "$apps/bin/satty" "$home/.local/bin/satty"
    as_user -d "$home/.local/share/applications" "$icons" "$icons/hicolor" \
        "$icons/hicolor/scalable" "$icons/hicolor/scalable/apps"
    as_user -m 644 "$apps/share/applications/satty.desktop" "$home/.local/share/applications/"
    as_user -m 644 "$apps/share/icons/hicolor/scalable/apps/satty.svg" "$icons/hicolor/scalable/apps/"
else
    echo "no Satty: build it with apps/build-satty.sh to edit screenshots" >&2
fi
# What reads AirPods, if apps/build-pods.sh built it.
if [ -e "$apps/bin/pods" ]; then
    as_user -m 755 "$apps/bin/pods" "$home/.local/bin/pods"
else
    echo "no Pods: build it with apps/build-pods.sh for the battery and noise control of AirPods" >&2
fi
# What brings the tray icons of Windows programs to the panel, if apps/build-xembsni.sh built it.
if [ -e "$apps/bin/xembsni" ]; then
    as_user -m 755 "$apps/bin/xembsni" "$home/.local/bin/xembsni"
else
    echo "no xembsni: build it with apps/build-xembsni.sh for the tray icons of Windows programs" >&2
fi
as_user -m 755 session/lux-session "$home/.local/bin/lux-session"
as_user -m 755 dev/check-calendars.py "$home/.local/bin/check-calendars"
# The lock screen: its script, layout, styles and picture.
as_user -m 755 session/lux-lock "$home/.local/bin/lux-lock"
# Lux's own build of gtklock, if apps/build-gtklock.sh made it.
if [ -e "$apps/bin/lux-gtklock" ]; then
    as_user -m 755 "$apps/bin/lux-gtklock" "$home/.local/bin/lux-gtklock"
else
    echo "no lux-gtklock: the lock screen is Fedora's older gtklock; build it with apps/build-gtklock.sh" >&2
fi
as_user -m 755 session/lux-ibus "$home/.local/bin/lux-ibus"
# Vicinae: what picks between Lux's own build and the packaged one, and that build, if
# apps/build-vicinae.sh made it.
as_user -m 755 session/lux-vicinae "$home/.local/bin/lux-vicinae"
rm -rf "$home/.local/lib/lux-vicinae"
# The one built for the host first: the other may need another Qt than the host has.
vicinae=apps/build/prefix-luxdev/lib/lux-vicinae
[ -e "$vicinae/vicinae-server" ] || vicinae=$apps/lib/lux-vicinae
if [ -e "$vicinae/vicinae-server" ]; then
    as_user -d "$home/.local/lib" "$home/.local/lib/lux-vicinae"
    as_user -m 755 "$vicinae/vicinae" "$vicinae/vicinae-server" "$home/.local/lib/lux-vicinae/"
    if ldd "$vicinae/vicinae-server" 2>&1 | grep -q 'not found'; then
        echo "Lux's own Vicinae doesn't fit this system, so the launcher is the packaged one, with tiles; build it with apps/build-vicinae.sh --luxdev" >&2
    fi
else
    echo "no Vicinae of Lux's own: the launcher is the packaged one, with tiles; build it with apps/build-vicinae.sh --luxdev" >&2
fi
as_user -d "$home/.local/share/lux" "$home/.local/share/lux/lock"
# Of an earlier Lux, which had a light style too.
rm -f "$home/.local/share/lux/lock/light.css"
rm -rf "$home/.local/share/lux/accents"
as_user -m 644 session/lock/lock.ui "$theme"/gtklock/*.css shell/assets/wallpaper.jpg \
    "$home/.local/share/lux/lock/"
# What each accent color changes: Vicinae's theme, which lux-bridge puts in
# place, and the lock screen's colors.
as_user -d "$home/.local/share/lux/accents"
for folder in "$theme"/accents/*/; do
    accent=$home/.local/share/lux/accents/$(basename "$folder")
    as_user -d "$accent"
    as_user -m 644 "$folder"* "$accent/"
done
# The systemd user units lux-session starts. Not in ~/.config/systemd/user,
# which stays luxdev's own, to override them.
as_user -d "$home/.local/share/systemd" "$home/.local/share/systemd/user"
as_user -m 644 session/systemd/lux-* "$home/.local/share/systemd/user/"
autostart=app-@autostart.service.d
as_user -d "$home/.local/share/systemd/user/$autostart"
as_user -m 644 "session/systemd/$autostart/lux.conf" "$home/.local/share/systemd/user/$autostart/"
# The style of GTK 4 apps: lux-session makes ~/.config/gtk-4.0/gtk.css a link to it
# when there is no file. An earlier Lux copied its own there, or linked to
# gtk-glass.css. One that Lux didn't generate is luxdev's and stays.
rm -f "$home/.local/share/lux/gtk-glass.css"
as_user -m 644 "$theme"/gtk-4.0/*.css "$home/.local/share/lux/"
# Its line heights are for the palette's font only.
$fonts || sed -i '/^  line-height: /d' "$home/.local/share/lux/gtk.css"
gtk_css=$home/.config/gtk-4.0/gtk.css
if [ ! -L "$gtk_css" ] && [ -e "$gtk_css" ]; then
    if head -n 1 "$gtk_css" | grep -q '^/\* Generated by theme/generate.py'; then
        # Kept beside it, in case luxdev had changed it.
        mv -f "$gtk_css" "$gtk_css.before-link"
    else
        echo "$gtk_css is luxdev's own and stays; GTK 4 apps don't get Lux's style" >&2
    fi
fi
# Wayfire's settings, then the title bar section generated from the palette.
ini=$(mktemp)
{ cat session/wayfire.ini; echo; cat "$theme/wayfire/lux-decoration.ini"; } > "$ini"
as_user -m 644 "$ini" "$home/.config/lux/wayfire.ini"
rm -f "$ini"

# Vicinae, the launcher: Lux's theme and settings. settings.json is
# luxdev's own: made once, importing lux.json, whose values it overrides.
as_user -d "$home/.local/share/vicinae" "$home/.local/share/vicinae/themes" "$home/.config/vicinae"
for f in "$theme"/vicinae/themes/*.toml; do
    as_user -m 644 "$f" "$home/.local/share/vicinae/themes/"
done
as_user -m 644 "$theme/vicinae/lux.json" "$home/.config/vicinae/lux.json"
$fonts || sed -i 's/"family": ".*"/"family": "Adwaita Sans"/' "$home/.config/vicinae/lux.json"
if [ ! -e "$home/.config/vicinae/settings.json" ]; then
    printf '{\n  "imports": ["./lux.json"]\n}\n' > "$home/.config/vicinae/settings.json"
    chown "$user:$user" "$home/.config/vicinae/settings.json"
fi

# Brave: GTK's colors and window buttons instead of its own, as the start of a
# new profile. One that exists is luxdev's own: Settings > Appearance there.
brave=$home/.config/BraveSoftware
if [ ! -e "$brave/Brave-Origin" ]; then
    as_user -d -m 700 "$brave" "$brave/Brave-Origin" "$brave/Brave-Origin/Default"
    as_user -m 600 session/brave-preferences.json "$brave/Brave-Origin/Default/Preferences"
fi

# Sound: rates, the musicians' buffer, and what Settings > Sound chooses. Read
# at luxdev's next login.
pipewire=$home/.config/pipewire
wireplumber=$home/.config/wireplumber
as_user -d "$pipewire" "$pipewire/pipewire.conf.d" "$pipewire/jack.conf.d" \
    "$wireplumber" "$wireplumber/wireplumber.conf.d" "$home/.local/share/wireplumber" \
    "$home/.local/share/wireplumber/scripts" "$home/.local/share/wireplumber/scripts/lux"
for folder in pipewire.conf.d jack.conf.d; do
    as_user -m 644 "session/sound/$folder/50-lux.conf" "$pipewire/$folder/"
done
as_user -m 644 session/sound/wireplumber.conf.d/50-lux.conf "$wireplumber/wireplumber.conf.d/"
as_user -m 644 session/sound/scripts/lux/clock.lua "$home/.local/share/wireplumber/scripts/lux/"

# Desktop portals: which program answers what, and the screen sharing
# question. Then the default apps.
as_user -d "$home/.local/share/xdg-desktop-portal" "$home/.local/share/xdg-desktop-portal/portals" \
    "$home/.config/xdg-desktop-portal-wlr" "$home/.local/share/applications"
as_user -m 644 session/portals/lux-portals.conf "$home/.local/share/xdg-desktop-portal/"
as_user -d "$home/.local/share/dbus-1" "$home/.local/share/dbus-1/services"
as_user -m 644 session/portals/org.freedesktop.impl.portal.desktop.lux.service \
    "$home/.local/share/dbus-1/services/"
as_user -m 644 session/portals/lux.portal "$home/.local/share/xdg-desktop-portal/portals/"
as_user -m 644 session/portals/xdg-desktop-portal-wlr.ini "$home/.config/xdg-desktop-portal-wlr/Lux"
as_user -m 644 session/lux-mimeapps.list session/io.github.lexz451.Lux.Welcome.desktop \
    "$home/.local/share/applications/"

# AmpliTube's start command and menu entry, where apps/build-wineasio.sh made what it needs.
if [ -d apps/build/wine ]; then
    as_user -m 755 session/lux-amplitube "$home/.local/bin/lux-amplitube"
    as_user -m 755 session/lux-exe-icon session/lux-focus-window "$home/.local/bin/"
    entry=$home/.local/share/applications/io.github.lexz451.Lux.AmpliTube.desktop
    as_user -m 644 session/io.github.lexz451.Lux.AmpliTube.desktop "$entry"
    # Its own icon, which lux-amplitube has put there at an earlier start.
    if [ -e "$home/.local/share/lux/amplitube.png" ]; then
        sed -i "s|^Icon=.*|Icon=$home/.local/share/lux/amplitube.png|" "$entry"
        chown "$user:$user" "$entry"
    fi
    rm -rf "$home/.local/lib/lux-wine"
    as_user -d "$home/.local/lib"
    cp -r apps/build/wine "$home/.local/lib/lux-wine"
    chown -R "$user:$user" "$home/.local/lib/lux-wine"
fi

# Wayfire and its plugins, built by compositor/build.sh: the whole prefix,
# replacing the previous copy. Its binaries find their libraries relative to
# themselves, and lux-session points Wayfire at the plugins.
rm -rf "$home/.local/lib/lux-compositor"
as_user -d "$home/.local/lib"
cp -r "$compositor" "$home/.local/lib/lux-compositor"
chown -R "$user:$user" "$home/.local/lib/lux-compositor"

# Lux's settings app, a trial: only when settings/build.sh --luxdev built it.
if [ -d settings/build/luxdev ]; then
    # New files, not the old ones written over: Settings may be running, and a program that
    # has the compiled schemas open crashes when they change under it, the panel too.
    # As luxdev, and no chown of all of ~/.local: its toolboxes are in there, and their files
    # have to stay their root's.
    tar -C settings/build/luxdev/home/luxdev/.local --owner=0 --group=0 -c . |
        runuser -u "$user" -- tar -C "$home/.local" --no-same-owner --no-overwrite-dir -x
fi

# The calendar, mail, weather app and Google Drive, on trial: only when
# apps/build-luxdev.sh built them. What is installed is noted, to take it out again.
trial=apps/build/luxdev
if [ -d "$trial/local" ]; then
    tar -C "$trial/local" --owner=0 --group=0 -c . |
        runuser -u "$user" -- tar -C "$home/.local" --no-same-owner --no-overwrite-dir -x
    # Defaults, only where luxdev has none.
    (cd "$trial/skel" && find . -type f) | while read -r file; do
        # shellcheck disable=SC2016
        runuser -u "$user" -- sh -c '[ -e "$1" ] || { mkdir -p "${1%/*}" && cat > "$1"; }' \
            sh "$home/$file" < "$trial/skel/$file"
    done
    # systemd looks for the programs of login entries only in the system's folders. An
    # entry the user turned off has another Exec line or none and stays.
    for entry in io.github.c9dev.PenguinMail com.github.KiwiWeather; do
        entry=$home/.config/autostart/$entry.desktop
        [ ! -e "$entry" ] || runuser -u "$user" -- \
            sed -i -E "s#^Exec=(penguin-mail|kiwi-weather) #Exec=$home/.local/bin/\1 #" "$entry"
    done
    (cd "$trial/local" && find . ! -type d) | runuser -u "$user" -- tee "$trial_list" > /dev/null
    runuser -u "$user" -- update-desktop-database -q "$home/.local/share/applications" || true
    for package in python3-lxml evolution-data-server evolution-ews-core webkitgtk6.0 gvfs-goa gvfs-fuse; do
        rpm -q --quiet "$package" || echo "the apps on trial need $package: sudo dnf install $package" >&2
    done
fi

# Lux's defaults for GNOME's settings, over a copy of the schema they change:
# GLib looks in the user's data folder before the system's. A default doesn't
# touch what luxdev chose. After the settings app, whose schemas share the folder.
schemas=$home/.local/share/glib-2.0/schemas
as_user -d "$home/.local/share/glib-2.0" "$schemas"
as_user -m 644 /usr/share/glib-2.0/schemas/org.gnome.desktop.enums.xml \
    /usr/share/glib-2.0/schemas/org.gnome.desktop.interface.gschema.xml \
    /usr/share/glib-2.0/schemas/org.gnome.desktop.wm.preferences.gschema.xml \
    /usr/share/glib-2.0/schemas/org.gnome.system.location.gschema.xml \
    session/20_lux.gschema.override "$schemas/"
# The same for IBus, where it's installed.
if [ -e /usr/share/glib-2.0/schemas/org.freedesktop.ibus.engine.hangul.gschema.xml ]; then
    as_user -m 644 /usr/share/glib-2.0/schemas/org.freedesktop.ibus*.gschema.xml \
        session/21_lux-ibus.gschema.override "$schemas/"
fi
# The fonts: the same defaults, and what programs get that ask for just "sans-serif",
# which lux-session links to.
if $fonts; then
    as_user -m 644 "$theme/gschema/22_lux-fonts.gschema.override" "$schemas/"
    as_user -m 644 "$theme/fontconfig/50-lux-fonts.conf" "$home/.local/share/lux/fonts.conf"
else
    rm -f "$schemas/22_lux-fonts.gschema.override" "$home/.local/share/lux/fonts.conf"
fi
# The icon theme, which lux-tiles makes at login.
as_user -m 644 "$theme/gschema/23_lux-icons.gschema.override" "$schemas/"
glib-compile-schemas "$schemas"
chown "$user:$user" "$schemas/gschemas.compiled"

install -o root -g root -m 644 session/io.github.lexz451.Lux.Dev.desktop \
    /usr/share/wayland-sessions/io.github.lexz451.Lux.Dev.desktop

echo "installed Lux into $home; pick \"Lux (dev)\" on the login screen as $user"
