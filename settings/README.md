# settings

Lux's settings app, a trial: GNOME Settings at the release pinned in
`build.sh`, with the patches in `patches/` and Lux's own pages (`pages/`, in
Rust) linked in. What the trial found is in `docs/settings-trial.md`.

- `build.sh`: downloads the release, checks it, patches it and builds it.
  GNOME's source is never in this repo.
- `patches/0001`: starts under Lux only, with a name, app ID, settings and
  files of its own, so it can sit beside GNOME's.
- `patches/0002`: leaves out GNOME's own pages, and hides what does nothing on
  Lux. What is hidden is one list, `shell/lux-hidden.c`: when something starts
  to work, delete its line.
- `patches/0003`: links `pages/` and adds its pages to the sidebar.
- `patches/0004`: Appearance starts from Lux's wallpaper, not GNOME's.
- `patches/0005`: a group of Lux's on GNOME's Sound page: sample rate, buffer
  size, the Pro Audio profile and what is in use (`pages/src/sound.rs`,
  `pro_audio.rs`). WirePlumber holds the first two (`session/sound/`); where it
  doesn't know them, the group is hidden.
- `patches/0006`: the sidebar's rows are 36px high instead of 43.
- `patches/0007`: the accent colors on the Appearance page as Lux shows them,
  as pastels (`theme/README.md`).
- `patches/0008`: key repeat on the Keyboard page, from GNOME's Accessibility
  page, which is left out.
- `patches/0011`: the Fingerprint row on the Users page without GDM, whose setting
  GNOME asks first. It's there when there's a reader.
- `patches/0018`: with several accounts, the page to pick a finger asks for one that no other
  account uses: some readers can't tell two accounts' same finger apart.
- `patches/0012`: answers in GNOME Settings' place where that isn't installed, and says so
  when an app asks for a page that is left out (below).
- `patches/0013`: Online Accounts comes to the front when a sign-in in the browser is
  done, an app that asks twice gets one window, and a fault of GNOME Online Accounts
  no longer hangs Settings when animations are off.
- `patches/0014`: the switch for Google Drive in Files on the Online Accounts page, and a row
  to sign in again for an account that may not use Drive yet. It shows
  only on an image that has Google Drive (`apps/google-drive.md`).
- `patches/0015`: each section's symbol in a color of its own, in the sidebar and in
  search results. A new section needs a line in `shell/style.css`, or it stays white.
- `patches/0016`: the Weather page, and the switches for see-through windows and the
  top bar on the Appearance page.
- `pages/`: the Dock, Lock Screen, Screen Capture, Startup Apps and Weather pages. They share the code
  that reads and writes the settings with the shell (`shell/src/ini.rs`,
  `dock/config.rs`, `capture/config.rs`, `weather_config.rs`, `windows_config.rs`). `lock_config.rs` is the page's own,
  since `session/lux-lock` is a script; a test compares the two.
  `data/wallpapers.xml` lists Lux's wallpapers on the Appearance page, and
  `data/backgrounds/README.md` says where they come from.

## Build

It needs a toolbox of its own, `lux-settings` (about 500 packages, none of
them for `lux-dev`), with Fedora 45: 44 is too old for GNOME Settings 51.

```sh
toolbox create -y --distro fedora --release 45 lux-settings
toolbox run -c lux-settings sudo dnf install -y dnf5-plugins
toolbox run -c lux-settings sudo dnf builddep -y gnome-control-center
toolbox run -c lux-settings sudo dnf install -y cargo rust rustfmt clippy git patch
```

Two of the apps are built in it too (`apps/README.md`); Penguin Mail also needs
`webkitgtk6.0-devel`.

```sh
settings/build.sh             # into settings/build/prefix
settings/build.sh --luxdev    # for luxdev; session/install-dev.sh copies it
settings/build.sh --usr       # for /usr; image/Containerfile copies it
settings/build.sh --source    # only fetch, patch and check the source
settings/build.sh --clean     # start over
```

**Don't run it in your own session to try it out.** It changes the real
machine: network, users, printers, the clock. Opening the Bluetooth page alone
makes the computer visible to others. Use the `luxdev` session, knowing that
those pages still change the machine there.

## Changing the patches, or moving to a new release

```sh
tar -xf settings/build/gnome-control-center-*.tar.xz -C <scratch folder>
cd <scratch folder>/gnome-control-center-*
git init -q && git add -A && git commit -qm base
git am <repo>/settings/patches/*.patch
# edit, commit --fixup, rebase --autosquash, then:
git format-patch --no-signature --zero-commit -N -o <repo>/settings/patches <base commit>
```

For a new release, change `VERSION` and `SHA256` in `build.sh` first. The build
stops when a patch doesn't fit exactly, or when an option to hide is gone from
its page. It can't notice a *new* option that does nothing: read the release's
changes to the pages below.

## Every option

**Works** means something on Lux acts on it. **Password** means it asks for an
administrator's password, so it needs the session's polkit agent (`lux-polkit.service`)
and GNOME Settings' polkit policies (`docs/settings-trial.md`, packaging). Which of
these were tried, and how, is in `docs/settings-trial.md`.

| Page | Works | Hidden, and why | Needs the bridge |
| --- | --- | --- | --- |
| Wi-Fi | on/off, networks and their options, saved and hidden networks, sharing by QR code, hotspot; Airplane Mode (needs `lux-rfkill.service`) | | |
| Network | wired, VPN and Bluetooth connections, with all their options | Proxy: GLib and most browsers follow it only when the desktop is GNOME | |
| Bluetooth | on/off, pairing, devices (needs `lux-rfkill.service`) | | |
| Sound | output and input device, configuration, volume, balance, fade, subwoofer, speaker test, volume per app; Lux's: sample rate, buffer size, Pro Audio, what is in use | Alert Sound: nothing plays it | |
| Power | battery levels, battery charging limit, connected devices, power mode | Power button, dimming, automatic brightness, automatic power saver, screen blank, automatic suspend: gnome-settings-daemon does these. Battery percentage: the panel has none | |
| Appearance | accent color; see-through windows, off by default; music and the weather in the top bar; Match the Notch, only on a computer with one; background: Lux's wallpaper, those installed for GNOME, or a picture of your own | Light or dark style: Lux has one, a dark one | the accent color, for apps and Vicinae |
| Weather | your location or a city, searched in the list on the computer, or off; the switch for finding the location; Celsius or Fahrenheit; who the data is from. The search and that name come from `lux-weather` | | `lux-weather` |
| Dock | icon size, magnification, window previews, the trash, hiding | | |
| Lock Screen | time until it locks, on battery (shown only with one) and plugged in; time until a locked screen turns off; time until a computer on battery sleeps (shown only with a battery) | | |
| Screen Capture | folders, pointer, window shadow, frame rate, thumbnail | | |
| Apps | default apps; per app: open, details, files and links, storage, required permissions | Permissions (search, notifications, background, screenshots, wallpaper, sounds, shortcuts, camera, microphone, location) and "not sandboxed": not checked one by one with Lux's portals yet, or GNOME Shell's. Global Shortcuts, Removable Media: GNOME Shell | |
| Startup Apps | the apps that open at login, on and off, from the next login. Another desktop of the same user follows it too. Adding one: apps do that themselves | | |
| Printers | add and remove (password), options, jobs, details, default printer | | |
| System | Software Updates, shown only when GNOME Software is installed | Remote Desktop: GNOME's. Secure Shell: not one of Lux's pages | |
| Region & Language | language, for the account and for the login screen (password), from the next login | Formats: gnome-session applies them | |
| Date & Time | automatic time, date and time, time zone (password) | Automatic time zone: gnome-settings-daemon. First day of the week, clock and calendar: Lux's have a fixed format | |
| Users | picture, name, password, fingerprint, automatic login, administrator, language, add and remove (mostly password) | | |
| About | device name (password), system and hardware details, GNOME's donate link | GNOME version | |
| Mouse & Touchpad | primary button (on a touchpad it moves the corner for Corner Push; two-finger push and tapping stay), pointer speed, acceleration, scroll direction; touchpad: off while typing, off while a mouse is connected, speed, secondary click, tap to click, two-finger or edge scrolling, scroll direction; Test Settings | Touchpad on/off: Wayfire can only turn it off while a mouse is connected. Pointing Stick: to Wayfire it is a mouse, and follows the mouse's options | |
| Keyboard | input sources, keyboard layouts and input methods (IBus and its engines, such as Pinyin, Anthy and Hangul): add, remove, order, view (needs `tecla`), an input method's own settings; key repeat, its speed and delay; shortcuts (a page of Lux's own): change, turn off, reset; alternate characters key, compose key | A source per window: Mutter's. Shortcuts for own commands: only in `wayfire.ini` | |
| Displays | for each screen: on or off, resolution, refresh rate, scale, orientation; where they are beside each other; with several screens, join or mirror them (offered when they have a resolution in common; always upright while mirroring). After Apply it asks to keep them, or the old ones come back in 20 seconds. Night Light (needs `wlsunset`): on or off, hours, color temperature; the colors change at once at the hour, and a new temperature shows only at night | Night Light's schedule choice: there is no location, so the hours always count. Primary display: the panel and dock are on every screen. | |
| Online Accounts | add an account, choose what apps may use of it, sign in again (not email, see below), remove it: Google (with its drive only on an image that has it), Microsoft 365, Exchange, Nextcloud, email (IMAP and SMTP), calendars, contacts and files (WebDAV), Fedora, Kerberos. Files shows the files of Microsoft 365, Nextcloud and WebDAV. Mail, calendars and contacts wait for an app that uses them | | |
| Notifications | | everything: `lux-notifications` doesn't read these settings yet | |

`lux-bridge` passes the Mouse & Touchpad and Keyboard options on to Wayfire
(`shell/src/bridge/input.rs`; what else it follows is in `session/README.md`).
Night Light is its `wlsunset` (`shell/src/bridge/night_light.rs`).
The Displays page asks it too (`shell/src/bridge/displays.rs`), and the
`lux-displays` plugin applies and keeps time (`compositor/README.md`).
It also drives IBus for input methods (`shell/src/bridge/input_method.rs`). Opening
the Keyboard page starts IBus, if it's installed, to list them.
The accent color reaches apps through it too (`shell/src/bridge/accent.rs`).
`lux-shell` reads the background itself (`shell/src/background.rs`).

Left out of the build: Color, Multitasking, Privacy, Search, Sharing,
Accessibility, Wellbeing, Mobile Network and Wacom.

Known gap: search matches GNOME's keywords for a whole page, so "suspend" still
finds Power and "shortcut" finds Keyboard. Changing the keywords would
lose their translations. Adding names after them doesn't: `build.sh` does so for
Online Accounts ("Microsoft", "Outlook", "Apple", "iCloud", "Email").

## Online accounts

The page is a window on GNOME Online Accounts (GOA), a service of its own that keeps
the accounts. Passwords go to the password store (gnome-keyring), the rest to
`~/.config/goa-1.0/accounts.conf`.

- **Google and Microsoft 365** sign in with the default browser. When that's done, also
  when it was refused, Settings comes to the front. Closed meanwhile, it never gets the
  answer: start again. Google names the program "GNOME", since GOA's registration there
  is GNOME's.
- **Brave goes back to Settings without asking** in new profiles
  (`session/brave-preferences.json`). In one from before that, it asks "Open GNOME OAuth2
  Handler?" and highlights Cancel: the other button is the right one. Not tried with other
  browsers.
- **Apple** has no button of its own: iCloud takes the Email Server and WebDAV ones, with
  an app-specific password. Not tried here; in GOA's issue 369 mail and contacts work that
  way and the calendar doesn't.
- **Password store locked,** as after a login with a finger: it asks to unlock it as
  soon as an account is needed, in a window that stays above the others
  (`session/wayfire.ini`). On Cancel the accounts show an error, and one added
  then is listed without its password. When that window is left open for two minutes and an
  app keeps asking, GOA answers nobody after it, until the next login. Not reported yet.
- **When a sign-in stops working,** GOA sends a notification that opens the account, to
  sign in again there.
- **Email accounts can't sign in again:** the window logs in and then hangs, and nothing is
  saved. A bug of GOA's (3.58.1 and its main branch: `refresh_account` in
  `goaimapsmtpprovider.c` never sets `data->object`). After a new password at the
  provider there's no notification and no error on the page either: GOA takes the mail
  server's refusal for any other failure. In both cases, remove the account and add it
  again.
- **A wrong WebDAV password is accepted** with some servers, such as Radicale: GOA only
  asks what they can do, which they tell without a login.
- **When GOA stops,** the page looks as if there were no accounts, as GNOME's does. Opening
  the page again brings them back.

**Other apps open the page** by GNOME Settings' names. Calendar, Contacts, Geary and
GOA's notifications ask `org.gnome.Settings` on D-Bus, and Stamp starts
`gnome-online-accounts-panel.desktop`. `build.sh --usr` installs a file for each,
and `lux-settings` takes the D-Bus name while it runs, unless GNOME Settings is
installed. The two files aren't where GNOME Settings' package has them, so that it can
still be installed (`docs/decisions.md`, 2026-12-25).

Files asks for Search, Privacy (for the trash and the file history) and Sharing, which are
left out here: Settings opens and says that it doesn't have the page.

On a developer's machine and for `luxdev` the names stay GNOME's. Where GNOME Settings is
installed, all these buttons do nothing in a Lux session, because it only runs under GNOME: try
them on the image, or in a container of it. Evolution runs `gnome-control-center` itself, and finds nothing on the image.

To try the page without a real account, in a container of the image with a bus of its
own, never in a toolbox, which shares your accounts: a local mail server (dovecot)
and `example.test` addresses.
