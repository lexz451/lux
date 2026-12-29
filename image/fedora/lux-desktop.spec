# Lux as packages for regular Fedora. build-rpms.sh makes them: it puts the
# finished programs beside the files of this repo, and the package lists that
# are included below. The files are laid out by the image's own scripts, so
# there is one list of them. README.md has what each package is.

%global app_id io.github.lexz451.Lux
%global compositor /usr/lib/lux-compositor

# The programs are finished ones; what they were built from isn't here.
%global debug_package %{nil}
# Wayfire's own libraries are for Lux's Wayfire only, not for Fedora's packages.
%global __provides_exclude_from ^%{compositor}/.*$
# Evolution Data Server only where it's installed: lux-events' unit skips it elsewhere.
%global __requires_exclude_from ^%{_bindir}/lux-events$
%global __requires_exclude ^lib(wf-(config|utils)|wayfire-[a-z-]+)\\.so.*$

Name:           lux-desktop
Version:        %{lux_version}
Release:        1%{?dist}
Summary:        The Lux desktop: shell, compositor and session
# Lux's own; Wayfire is MIT, gtklock and Vicinae GPL-3.0.
License:        GPL-3.0-or-later AND GPL-3.0-only AND MIT
URL:            https://github.com/lexz451/lux
Source0:        lux-desktop.tar
ExclusiveArch:  aarch64 x86_64

BuildRequires:  python3
BuildRequires:  systemd-rpm-macros
# The startup screen's pictures (../stage/lux-image-plymouth).
BuildRequires:  pango
BuildRequires:  vercel-geist-vf-fonts
BuildRequires:  vercel-geist-mono-vf-fonts
BuildRequires:  plymouth-theme-spinner

%include %{_sourcedir}/requires-desktop
Recommends:     lux-settings = %{version}-%{release}
Recommends:     lux-repos
Recommends:     satty
Provides:       bundled(wayfire) = 0.11.0
Provides:       bundled(gtklock) = 5.0.1
Provides:       bundled(vicinae) = 0.31.2

%description
Lux, a desktop on Wayfire: panel, dock, notifications, screen capture, lock
screen and launcher settings. It is in the list of desktops on the login screen
that is there. For Lux's own login and startup screens, install lux-login too.

%package -n lux-settings
Summary:        Lux's settings app
# GNOME Settings with patches, and Lux's own pages.
License:        GPL-2.0-or-later AND GPL-3.0-or-later
Requires:       lux-desktop = %{version}-%{release}
%include %{_sourcedir}/requires-settings

%description -n lux-settings
GNOME Settings as Lux has it, with Lux's own pages. It can be installed together
with GNOME Settings itself.

%package -n lux-login
Summary:        Lux's login and startup screens
License:        GPL-3.0-or-later
Requires:       lux-desktop = %{version}-%{release}
%include %{_sourcedir}/requires-login
%{?systemd_requires}

%description -n lux-login
Lux's login screen, on greetd, and its startup screen, on Plymouth. Where
another login screen is on already, that one stays until this one is chosen:
sudo systemctl enable --force greetd.service

%package -n lux-repos
Summary:        The package sources Lux needs besides Fedora's
License:        GPL-3.0-or-later
BuildArch:      noarch

%description -n lux-repos
Brave's own repository and the COPR of Vicinae, Lux's launcher, with their
signing keys. Install it before lux-desktop.

# After the others: its Version would be theirs too.
%package -n satty
Version:        %{satty_version}
Summary:        Screenshot editor
License:        MPL-2.0
URL:            https://github.com/gabm/Satty

%description -n satty
The editor Lux opens screenshots in, as its authors release it. A package of its
own, so that another build of it can take its place.

%prep
%setup -q -n lux-desktop

%build
python3 theme/generate.py

%install
root=%{buildroot}
image/stage/lux-image-install "$root"
cp -a built/lux-compositor "$root%{compositor}"
cp -a image/files/. "$root/"
cp -a image/fedora/files/. "$root/"
sed "s|^to=|&$root|" image/stage/lux-image-plymouth | sh -eu

# Files of other packages, which stay theirs. In place of greetd's and
# Plymouth's there are Lux's own (fedora/files). gtklock can't be told to take
# another one: see README.md.
rm "$root/etc/greetd/config.toml" "$root/etc/greetd/environments" \
    "$root/etc/pam.d/gtklock" "$root/etc/plymouth/plymouthd.conf"
# The user's language. And settings only bootc reads: README.md has GRUB's.
rm -r "$root/etc/locale.conf" "$root/usr/lib/bootc" "$root/usr/lib/bootupd"

# PAM: in /usr, where a file of the same name in /etc replaces it.
# password-auth instead of system-auth, as in GDM's: with a finger enrolled,
# Fedora's system-auth asks for it first and a typed password would wait.
mkdir -p "$root/usr/lib/pam.d"
mv "$root/etc/pam.d/lux-finger" "$root/etc/pam.d/lux-finger-wait" "$root/usr/lib/pam.d/"
sed 's/system-auth/password-auth/' "$root/etc/pam.d/greetd" > "$root/usr/lib/pam.d/lux-login"
rm -r "$root/etc/pam.d"

# Lux's defaults for GNOME's settings only on Lux, not on a GNOME beside it.
# GLib can't do that for the clock's format, which has a default for each region.
sed -i 's/^\[\(.*\)\]$/[\1:Lux]/; /^clock-format=/d' "$root"/usr/share/glib-2.0/schemas/2*_lux*.gschema.override
# The same for the fonts of programs that ask for just "sans-serif": lux-session links to it.
mv "$root/usr/share/fontconfig/conf.avail/50-lux-fonts.conf" "$root/usr/share/lux/fonts.conf"
rm -r "$root/usr/share/fontconfig" "$root/etc/fonts"

mkdir -p "$root/etc/yum.repos.d" "$root/etc/pki/rpm-gpg"
install -m 644 image/repos/*.repo "$root/etc/yum.repos.d/"
install -m 644 image/repos/RPM-GPG-KEY-* "$root/etc/pki/rpm-gpg/"

# Settings. Fedora makes these two for all packages together.
settings=built/settings/usr/share
rm -f "$settings/glib-2.0/schemas/gschemas.compiled" "$settings/icons/hicolor/icon-theme.cache"
# Paths GNOME Settings has too: dnf refuses an update of it as long as one
# has other contents here. So without what only developers need, and the permissions,
# whose translations change with each release, under names of Lux's own. What is
# left, pictures and sounds, is checked by check-rpms.sh.
rm "$settings/pkgconfig/gnome-keybindings.pc" "$settings"/gettext/its/*.its "$settings"/gettext/its/*.loc \
    "$settings/dbus-1/interfaces/org.gnome.GlobalShortcutsRebind.xml"
for file in "$settings"/polkit-1/actions/org.gnome.controlcenter.*.policy; do
    mv "$file" "${file%/*}/%{app_id}.Settings.${file##*/org.gnome.controlcenter.}"
done
mv "$settings/polkit-1/rules.d/gnome-control-center.rules" "$settings/polkit-1/rules.d/lux-settings.rules"
(cd built/settings && find usr ! -type d ! -path 'usr/share/lux-settings/*' |
    sed -E 's|^|/|; s|^/usr/share/locale/([^/]+)/|%%lang(\1) &|') > settings.files
cp -a built/settings/usr/. "$root/usr/"

%post -n lux-login
%systemd_post greetd.service

%preun -n lux-login
# Back to the login screen there was before, if it's still installed.
if [ $1 -eq 0 ] && [ "$(readlink -f /etc/systemd/system/display-manager.service)" = /usr/lib/systemd/system/greetd.service ]; then
    systemctl --no-reload disable greetd.service || :
    for other in gdm sddm plasmalogin lightdm lxdm; do
        [ -e "/usr/lib/systemd/system/$other.service" ] || continue
        systemctl --no-reload enable "$other.service" || :
        break
    done
fi

%postun -n lux-login
[ $1 -ne 0 ] || rm -f /run/plymouth/plymouthd.defaults

%files
%{_bindir}/lux-agents
%{_bindir}/lux-bridge
%{_bindir}/lux-capture
%{_bindir}/lux-dock
%{_bindir}/lux-events
%{_bindir}/lux-gtklock
%license %{_datadir}/licenses/lux-gtklock/LICENSE
%{_bindir}/lux-ibus
%{_bindir}/lux-lock
%{_bindir}/lux-locker
%{_bindir}/lux-vicinae
/usr/lib/lux-vicinae
%license %{_datadir}/licenses/lux-vicinae/LICENSE
%{_bindir}/lux-notifications
%{_bindir}/lux-polkit
%{_bindir}/lux-session
%{_bindir}/lux-shell
%{_bindir}/lux-weather
%{_bindir}/lux-welcome
%{compositor}
%{_userunitdir}/lux-*
%dir %{_userunitdir}/app-@autostart.service.d
%{_userunitdir}/app-@autostart.service.d/lux.conf
%dir /usr/lib/systemd/logind.conf.d
/usr/lib/systemd/logind.conf.d/50-lux.conf
%{_datadir}/lux
%exclude %{_datadir}/lux/greeter.ini
%exclude %{_datadir}/lux/plymouthd.defaults
%{_datadir}/vicinae
%dir %{_datadir}/pipewire/pipewire.conf.d
%dir %{_datadir}/pipewire/jack.conf.d
%{_datadir}/pipewire/pipewire.conf.d/50-lux.conf
%{_datadir}/pipewire/jack.conf.d/50-lux.conf
%{_datadir}/wireplumber/wireplumber.conf.d/50-lux.conf
%{_datadir}/wireplumber/scripts/lux
%{_datadir}/glib-2.0/schemas/20_lux.gschema.override
%{_datadir}/glib-2.0/schemas/21_lux-ibus.gschema.override
%{_datadir}/glib-2.0/schemas/22_lux-fonts.gschema.override
%{_datadir}/xdg-desktop-portal/lux-portals.conf
%{_datadir}/xdg-desktop-portal/portals/lux.portal
%{_datadir}/dbus-1/services/org.freedesktop.impl.portal.desktop.lux.service
%{_datadir}/applications/lux-mimeapps.list
%{_datadir}/applications/%{app_id}.Welcome.desktop
%{_datadir}/wayland-sessions/%{app_id}.desktop
%dir %{_sysconfdir}/xdg/xdg-desktop-portal-wlr
%config(noreplace) %{_sysconfdir}/xdg/xdg-desktop-portal-wlr/Lux
%config(noreplace) %{_sysconfdir}/security/limits.d/50-lux-sound.conf
%dir %{_sysconfdir}/skel/.config
%{_sysconfdir}/skel/.config/guitarix
# In Brave's own folder, also when Brave comes later.
%dir /opt/brave.com
%dir /opt/brave.com/brave-origin
/opt/brave.com/brave-origin/initial_preferences

%files -n lux-settings -f settings.files
%{_datadir}/lux-settings

%files -n lux-login
%{_bindir}/lux-greeter
%{_libexecdir}/lux-login
%{_libexecdir}/lux-finger
%{_datadir}/lux/greeter.ini
%{_datadir}/lux/plymouthd.defaults
%{_datadir}/plymouth/themes/lux
%{_datadir}/polkit-1/rules.d/50-lux-greeter.rules
%config(noreplace) %{_sysconfdir}/greetd/lux.toml
/usr/lib/pam.d/lux-login
/usr/lib/pam.d/lux-finger
/usr/lib/pam.d/lux-finger-wait
%dir %{_unitdir}/greetd.service.d
%{_unitdir}/greetd.service.d/lux.conf
%{_unitdir}/greetd.service.d/lux-config.conf
%{_presetdir}/80-lux.preset
%{_tmpfilesdir}/lux.conf
%{_tmpfilesdir}/lux-plymouth.conf
/usr/lib/dracut/dracut.conf.d/50-lux.conf

%files -n lux-repos
%config(noreplace) %{_sysconfdir}/yum.repos.d/brave-browser.repo
%config(noreplace) %{_sysconfdir}/yum.repos.d/vicinae.repo
%{_sysconfdir}/pki/rpm-gpg/RPM-GPG-KEY-brave
%{_sysconfdir}/pki/rpm-gpg/RPM-GPG-KEY-vicinae

%files -n satty
%{_bindir}/satty
%{_datadir}/applications/satty.desktop
%{_datadir}/icons/hicolor/scalable/apps/satty.svg
%license %{_datadir}/licenses/satty/LICENSE
