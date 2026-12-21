#!/bin/sh
# Install the current build of Lux into the luxdev test user's home, plus the
# "Lux (dev)" session file for the login screen. Run from the repo root:
#
#   sudo session/install-dev.sh
#
# Build first: lux-shell in the lux-dev toolbox, and the theme
# (see CLAUDE.md). Safe to rerun after every rebuild.
set -eu

user=luxdev
home=/home/$user
shell_bin=shell/target/debug/lux-shell
theme=theme/build

if [ "$(id -u)" -ne 0 ]; then
    echo "run with sudo: sudo $0" >&2
    exit 1
fi
if ! id "$user" >/dev/null 2>&1; then
    echo "no user $user: create it with: sudo useradd -m $user && sudo passwd $user" >&2
    exit 1
fi
for f in "$shell_bin" "$theme/gtk-4.0/gtk.css" "$theme/labwc/rc.xml.snippet"; do
    if [ ! -e "$f" ]; then
        echo "missing $f: build the shell and the theme first (see CLAUDE.md)" >&2
        exit 1
    fi
done

as_user() { install -o "$user" -g "$user" "$@"; }

# Parents first: install -d gives the owner only to the last folder of each
# path, and would leave ~/.config and ~/.local owned by root.
as_user -d "$home/.config" "$home/.local" "$home/.local/share"
as_user -d "$home/.local/bin" "$home/.config/gtk-4.0" "$home/.config/labwc" \
    "$home/.local/share/themes"
as_user -m 755 "$shell_bin" "$home/.local/bin/lux-shell"
as_user -m 755 session/lux-session "$home/.local/bin/lux-session"
as_user -m 644 "$theme/gtk-4.0/gtk.css" "$home/.config/gtk-4.0/gtk.css"

# labwc config: the generated theme settings (light theme) and the shell's
# own labwc settings (session/labwc-rc.xml), wrapped as rc.xml.
rc=$(mktemp)
{
    echo '<?xml version="1.0"?>'
    echo '<labwc_config>'
    grep -v '^<!--' "$theme/labwc/rc.xml.snippet"
    cat session/labwc-rc.xml
    echo '</labwc_config>'
} > "$rc"
as_user -m 644 "$rc" "$home/.config/labwc/rc.xml"
rm -f "$rc"

for dir in "$theme"/themes/*/; do
    name=$(basename "$dir")
    rm -rf "${home:?}/.local/share/themes/$name"
    cp -r "$dir" "$home/.local/share/themes/$name"
    chown -R "$user:$user" "$home/.local/share/themes/$name"
done

install -o root -g root -m 644 session/io.github.lexz451.Lux.Dev.desktop \
    /usr/share/wayland-sessions/io.github.lexz451.Lux.Dev.desktop

echo "installed Lux into $home; pick \"Lux (dev)\" on the login screen as $user"
