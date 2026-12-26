Name:           lux-back
Version:        0.4
Release:        1%{?dist}
Summary:        Go back to how the system was before a change

License:        GPL-3.0-or-later
URL:            https://github.com/lexz451/lux
Source0:        lux-back
Source1:        lux-back.service
Source2:        00-lux-back.actions
Source3:        zz-lux-back.actions
Source4:        daily.conf
Source5:        config.toml
Source6:        test_lux_back.py
Source7:        profile.sh
Source8:        lux-back.desktop

BuildArch:      noarch
BuildRequires:  btrfs-patrol = 0.8.0
BuildRequires:  python3
BuildRequires:  systemd-rpm-macros

# It uses btrfs-patrol's own functions, so a new version is tried first.
Requires:       btrfs-patrol = 0.8.0
Requires:       libdnf5-plugin-actions >= 5.4
Requires:       coreutils >= 9.5
# lsinitrd, to see whether an initramfs is whole.
Requires:       dracut
Requires:       grub2-tools-minimal
Requires:       util-linux
# libnotify, to say on the desktop too that this is a snapshot, isn't here: desktops
# have it, and a system without one would get 77 packages with it.

%description
btrfs-patrol takes a snapshot before every change dnf makes. lux-back puts each
one in the start menu, stops dnf when there is none, keeps spare copies of the
kernels that have started, and goes back with one command, from anywhere.
Run "lux-back setup" after installing.

%prep
%build

%install
install -Dpm 0755 %{SOURCE0} %{buildroot}%{_bindir}/lux-back
install -Dpm 0644 %{SOURCE1} -t %{buildroot}%{_unitdir}
install -Dpm 0644 %{SOURCE2} %{SOURCE3} -t %{buildroot}%{_sysconfdir}/dnf/libdnf5-plugins/actions.d
install -Dpm 0644 %{SOURCE4} %{buildroot}%{_unitdir}/btrfs-patrol-snapshot.service.d/lux-back.conf
install -Dpm 0644 %{SOURCE5} %{buildroot}%{_sysconfdir}/btrfs-patrol/config.toml
install -Dpm 0644 %{SOURCE7} %{buildroot}%{_sysconfdir}/profile.d/lux-back.sh
install -Dpm 0644 %{SOURCE8} -t %{buildroot}%{_sysconfdir}/xdg/autostart

%check
%{python3} %{SOURCE6} %{SOURCE0}

%post
%systemd_post lux-back.service

%preun
%systemd_preun lux-back.service

%files
%{_bindir}/lux-back
%{_unitdir}/lux-back.service
%{_unitdir}/btrfs-patrol-snapshot.service.d/
%{_sysconfdir}/dnf/libdnf5-plugins/actions.d/*lux-back.actions
%{_sysconfdir}/profile.d/lux-back.sh
%{_sysconfdir}/xdg/autostart/lux-back.desktop
%dir %{_sysconfdir}/btrfs-patrol
%config(noreplace) %{_sysconfdir}/btrfs-patrol/config.toml
