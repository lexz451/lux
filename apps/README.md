# apps

Other people's programs that Lux builds itself, because Fedora doesn't package them,
has only an older release, or Lux changes something in them. One script each: a pinned version, checked against its commit,
built in a toolbox and never installed to `/usr`.

| Script | Program | On the image |
| --- | --- | --- |
| `build-satty.sh` | Satty, the screenshot editor | yes |
| `build-gtklock.sh` | gtklock, the lock screen's program | yes |
| `build-vicinae.sh` | Vicinae, the launcher, with symbols without tiles | yes |
| `build-din.sh` | Din, a calendar | preview |
| `build-penguin.sh` | Penguin Mail | preview |
| `build-kiwi.sh` | Kiwi Weather | preview |
| `build-google-drive.sh` | Google Drive in Files (`google-drive.md`) | preview, and a switch |

`patches/NAME/` has Lux's patches for a program, `penguin-skel/` what a new user's home gets
for Penguin Mail.

## Vicinae

The packaged Vicinae draws its symbols in white on colored tiles, and has no setting for
that. Lux's one patch (`patches/vicinae/`) gives the symbol the color instead. App icons
and pictures that extensions bring don't change.

- **What is built:** only `vicinae` and `vicinae-server`, into `lib/lux-vicinae`. The
  helpers and themes are the package's, which stays installed: one helper, for text
  snippets, needs a right that only a package can give it.
- **What runs:** `session/lux-vicinae` starts Lux's server if it's there, has the version
  of the package and finds all its libraries. Otherwise, and after two crashes in a
  session, the packaged one, with tiles. It says why:
  `journalctl --user -u lux-vicinae -b | grep lux-vicinae:`
- **An update:** when the COPR has a new Vicinae, the tiles are back until the version
  and commit in `build-vicinae.sh` are moved to the same one and it's built again. The
  image's build warns of that. An update of Qt can need a new build too.
- **To be rid of the patch:** Vicinae would need a "no tiles" setting. A request for one
  is drafted in `patches/vicinae/upstream-request.md`, not sent.

It needs more to build than the rest, all from `lux-dev`'s repositories:

```sh
toolbox run -c lux-dev sudo dnf install -y cmake ninja-build npm glaze numen-devel \
  qt6-qtbase-devel qt6-qtbase-private-devel qt6-qtdeclarative-devel \
  qt6-qtmultimedia-devel qt6-qtshadertools-devel qt6-qtsvg-devel qt6-qttools-devel \
  qtkeychain-qt6-devel layer-shell-qt-devel kf6-syntax-highlighting-devel \
  libqalculate-devel openssl-devel xcb-util-keysyms-devel libxkbcommon-x11-devel
apps/build-vicinae.sh
```

**For `luxdev`:** `apps/build-vicinae.sh --luxdev`, in `lux-settings` with the same packages. It runs
only with the Qt it was built with, and `lux-dev` may have another than the host. An image built from the
same version and patch has one that fits a host with the same Fedora: copy `/usr/lib/lux-vicinae` from it
to `apps/build/prefix-luxdev/lib/`, as was done on 2026-12-26. `install-dev.sh` says so when it doesn't fit.

The first build took 16 minutes with 3 jobs on an M2 and 1.6 GB of disk in
`apps/build/vicinae`, which can be deleted afterwards: then the next one starts over.
As many files compile at once as memory allows (`LUX_JOBS` sets it).

## The preview apps

Three apps on trial (`docs/decisions.md`, 2026-12-25). **They are off:** no normal image has
them, and nobody is shown them, until signing in with a real Google account was seen to
work.

**Never start them on your own desktop or in a toolbox.** A toolbox shares your home, your
password store and your online accounts. A VM or a throwaway container has its own.

### Trying them

In an image of their own, beside the normal one and half a GB larger. **This build hasn't been
run in one go yet.** Estimated from its single stages, the first time takes about ten minutes
on top of the normal build, most of it Penguin Mail (Google Drive takes one), at least 5 GB of memory (more when stages
run side by side) and 7 GB of disk. The VM has one disk, so this replaces the one it has:

```sh
image/build.sh --preview-apps
LUX_IMAGE=localhost/lux-preview-apps image/vm.sh disk
image/vm.sh
```

Or in the VM you have (for the one with regular Fedora, `image/fedora/README.md`), without a new image or disk. They are gone when it restarts, what you
did in them isn't: run the last line again. Its image must be from after they came to Lux
(2026-12-25), or calendar files open in Penguin Mail:

```sh
apps/build-din.sh --usr      # in the toolbox lux-settings (settings/README.md)
apps/build-penguin.sh        # there too, with webkitgtk6.0-devel installed in it
apps/build-kiwi.sh           # in lux-dev
apps/build-google-drive.sh   # in lux-settings, with rest-devel installed in it
image/vm.sh                  # start it; the rest from another terminal
image/vm.sh preview-apps     # then log out and in again
```

### For `luxdev`

With Google Drive and the calendar events of the notification pane (Alex, 2026-12-26). `luxdev` has
its own home, password store and accounts, so none of yours are reached. Everything goes into its
home:

```sh
sudo dnf install python3-lxml     # once. The rest is on Fedora Workstation already, or
                                  # install-dev.sh names it
apps/build-luxdev.sh              # needs what the three scripts above need, and in lux-settings
                                  # also what the google-drive stage of image/Containerfile installs,
                                  # evolution-data-server-devel, libical-glib-devel,
                                  # libgweather-devel and gtk4-layer-shell-devel
sudo session/install-dev.sh
```

`rm -r apps/build/luxdev` and `install-dev.sh` again take the programs out. Mails, events and accounts
stay in `luxdev`'s home. Google Drive is still off until its switch is turned on.

What's left to try before they can be on for everyone:

1. Settings > Online Accounts > Google, with an account that may break. In Din: its
   calendars show up; add, move and delete an event, look at it on the phone, and the
   other way around. In Penguin Mail: Add Account > Google offers that account first; read,
   send, archive, and see new mail announced with the window closed.
2. The same the next day: Google's permission is renewed every hour, and has to be after a
   night asleep too.
3. A reminder from Google's calendar comes once.

Google calendars belong in Din. Penguin Mail has a calendar too, but asks for a sign-in of its
own there, which Google is said to block.

### What comes with them

- **Fedora's packages** are in `image/stage/lux-image-preview-apps`, with what each is for.
  The largest are Evolution Data Server and WebKitGTK.
- **Evolution Data Server** holds the calendars. `lux-session` stops it at the end of a
  session and at the start of one: who logs in again within 10 seconds would otherwise get
  the old one, which can't read the password store.
- **Reminders** come from its `evolution-alarm-notify`, which `lux-session.target` starts,
  also with Din closed. Din sees it on D-Bus and leaves them to it, so each comes once. It
  still reminds of its own tasks and of when to leave. Its own reminders look better, but
  its helper reads the calendars once a day: an event added on the phone at noon for the
  evening would be missed. When the calendar service crashes, systemd starts the reminders'
  one again with it (a drop-in from `image/stage/lux-image-preview-apps`).
- **Defaults:** `session/lux-mimeapps.list` gives calendar files to Din and mail links to
  Penguin Mail where they're installed.
- **Penguin Mail starts at login,** in the panel's tray, for users made after it was
  installed (`penguin-skel/`). It only tells of new mail while it runs.

### What they can't do yet

- **Din, offline:** a repeating event in an online calendar can't be changed, only deleted as a
  whole; Din says so. Evolution Data Server would never sync that calendar again. A single
  event restored offline from Recently Deleted is missing in the window until Din is started
  again; the server has it.
- **Din:** a crash loses the event being typed, and a typed task is lost when its server can't
  be reached.
- **Invitations take two steps:** "Yes" in Penguin Mail only answers. "Add to Calendar" beside it
  puts the meeting in Din; the first time it asks which app to use.
- **Penguin Mail, offline:** reading, archiving and deleting a message is undone, with a technical
  error. Sending waits in the Outbox. A message being written can't be put aside as a draft:
  its window stays open, but a copy is on this computer. The sidebar counts a waiting
  message only after its first try has failed.
- **Kiwi Weather** writes numbers with a point in every language, and shortens some long titles.

### What is patched

Each patch says at its top what it does, why, and whether it can go upstream. None was offered
yet.

| | Patches |
| --- | --- |
| Din | **1** no jump to midnight in the week view, which moved events to a wrong time · **2** undo never deletes an online event first · **3** a changed occurrence is neither lost nor doubled when its series moves · **4** nor missing in the window · **5** other programs only read its own calendars · **6** Lux's font and accent color · **7** what was typed stays when it can't be stored · **8** offline, repeating events aren't changed, which stopped a calendar's sync for good · **9** an invitation opens also when Din is closed · **10** stored events show at once, and sync as soon as the network is back · **11** Enter on an event edits it, not deletes it |
| Penguin Mail | **1** new Gmail mail is announced · **2** also during the first download · **3** a dead connection is noticed in half a minute, not ten · **4** an open message is kept on this computer too · **5** the Google account from Settings is offered first · **6** a draft opens only once, so it can't be sent twice |
| Kiwi Weather | **1** Lux's look, the region's units · **2** the desktop's 12 or 24 hours · **3** cities in other scripts · **4** no language runs off the window · **5** the last forecast without a network, with its age |

Against losing something: Din 1, 2, 3, 5, 7, 8 and 11, and Penguin Mail 4 and 6. No update without them,
or without a look at whether upstream does it now.

Din brings 20 Python packages in a folder of its own, `/usr/lib/din`, which no other program
sees. Fedora lacks ten of them and has one too old. Their versions and checksums are in Din's
release.

### Updating one

1. Put the new tag and its commit into the script: `git ls-remote URL 'refs/tags/TAG*'`, the
   line with `^{}` if there is one. Penguin Mail is on a commit between two releases: move to
   the first release after 1.1.4.
2. Read its change notes. Remove a patch when upstream has fixed the same.
3. Run the script. It stops at a patch that doesn't fit exactly.
4. What else can change:
   - Din: new packages under `Requires:` in its `build-aux/packages/din.spec`. Among its Python
     packages, one that is compiled must have files for x86_64 and aarch64.
   - Penguin Mail: whether it still reads what `penguin-skel/` sets.
   - Kiwi Weather: a new language needs a line in `patches/kiwi/updated-ago.txt`.
5. Their own tests, in the source: `cargo test` for Kiwi Weather and Penguin Mail. For Din
   `tests/`, in a container only, since some use Evolution Data Server.
6. Try it in the VM: for each patch, what it's for.

Penguin Mail reads what strangers send: don't let its security fixes wait.

### When a patch no longer applies

See first whether upstream fixed the same: then it goes. Otherwise fit it to the new release,
in a clone outside this repo:

```sh
git clone URL work && cd work && git checkout OLD     # a tag or a commit
git am LUX/apps/patches/NAME/*.patch                  # as they were
git rebase --onto NEW OLD                             # stops where one doesn't fit
rm LUX/apps/patches/NAME/*.patch
git format-patch -N --zero-commit --no-signature -o LUX/apps/patches/NAME NEW
```

Later patches may need earlier ones: Din's third uses the second. If one can't be fitted
soon, stay on the old release. For a security fix that can't wait, leave out a patch that
only changes looks or comfort, never one from the list above.
