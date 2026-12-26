# Google Drive in Files

A preview. With it, a Google account from Settings > Online Accounts puts the drive in the
sidebar of Files. It isn't in the image yet, and where it is, it's off until the user turns it on.

GNOME switched Google Drive off in GNOME 50: the library it stood on had nobody left. A
new backend for gvfs, the part of GNOME that mounts such things, is waiting in merge request 323
of GNOME/gvfs. `build-google-drive.sh` builds it at a fixed commit, for the releases of gvfs and
GNOME Online Accounts in Fedora 45, with Lux's patches.

**No real account was tried with these patches.** All that is said here was seen with a pretend
Google (`tests/google-drive/`) or read in the code and in Google's documentation. Until Alex has
tried it with a real one (below), it stays a preview.

## Turning it on

Settings > Online Accounts > **Google Drive in Files**, then add the Google account and allow
access to Google Drive on Google's page. While it's off, Google is asked for nothing about Drive.

**An account that was there before has to be removed and added again:** it hasn't asked Google for
Drive, and only a new sign-in does. The switch says so, and so does Files when it opens
such a drive. Turned off, the drive is gone from the sidebar at once, or at the next login if it was
open.

The switch is a file, `~/.config/lux/google-drive`. Lux's accounts library looks for it, and
nothing else does.

## What may never happen

There is always a way back. Nothing is deleted for good, a transfer that failed is never
reported as done, and no original goes before its copy is known to be whole.

- **Deleted, overwritten and moved-off files** go to Drive's trash, where they stay for
  30 days. The code has no request left that deletes for good.
- **A save over a file** makes a new version. Drive keeps the old ones for
  about 30 days.
- **Reading** compares size and checksum with Google's at the end. If they differ, the last read
  fails, so a move off the drive stops before the original goes.
- **Writing** is done when Google has the same bytes. The new version is made by the last
  piece, so a program that is killed or cancels leaves the old file as it was.
- **Programs that don't know gvfs** (`cp`, `mv`, `rsync`, most that aren't GNOME's) write through a
  folder in `/run/user`, and get an error when the file wasn't saved. Fedora's folder tells
  them that all went well, and `mv` then deletes the only copy, also on a WebDAV share.
  Lux's own is used for every drive and share, also while Google Drive is off.
- **What such a program could not save** is kept in "Not saved on Google Drive" in the home
  folder, with a notification: not every program looks at the error.
- **Changed on the web** since a program opened it: the save is refused, if the program
  says what it had read. Text Editor does, by the time of the
  change, so not within the same second. Others write a new version over it.
- **Google Docs, Sheets and Slides** can't be moved off, only copied: what arrives is an
  export (.docx, .xlsx, .pptx), not the document. The move leaves that export here, says
  why, and the document stays.
- **Two files of one name** are both there. Files shows both with their name; in a terminal
  the second is called "name - ID.txt".

## Limits

On the drive itself:

- **Changed on the web in the moment it is moved off:** the copy here is the version that was
  read, and the newer one is in Drive's trash.
- **What was changed on the web** shows when the folder is opened or asked for again, not by
  itself in an open window.
- **A failed upload starts over.** There is no going on where it broke off.
- One request without an answer holds up only what asked for it. gvfs does ten things at a
  time for a drive: with ten of them waiting, the rest does, too.

Through the folder in `/run/user`, for programs that don't know gvfs:

- **Such a program that is killed while it writes** leaves half a file as the new version: gvfs
  can't tell that from the end of a file. The old version is in Drive's history.
- **Adding to a file** (`>>`) and changing a part of one isn't possible on Google Drive and WebDAV:
  programs get an error, and the file stays as it was. On Windows shares it works.
- **LibreOffice can't save there,** on Google Drive and WebDAV, for that reason. It says so, the old
  document stays, and a file named `lu….tmp` is left behind. From Files it may open documents in
  another way, which wasn't tried.
- **A program that syncs a file (`fsync`) and then writes on** gets an error: the
  file is on the drive as it was at the sync.
- **Two programs can't read and write one file at the same time:** the one that comes second to
  read is told that it's busy.
- **The shell's own `echo text > file`** says nothing when it fails, which is how shells are. The
  notification comes.
- **`rsync -a` copies nothing** and says so: the drive has no permissions to set. `rsync -r` copies
  the files, and ends with error 23 for the same reason.
- Closing a file waits until all of it is uploaded, so a program may stand still for that long.

## What is patched

Each patch says at its top what it does and whether it can be offered to GNOME. None was offered yet.

| `patches/google-drive/` | |
| --- | --- |
| **1** | builds the backend in gvfs's release, without the rest of the merge request |
| **2, 3** | an answer isn't read past its end; `+` in names |
| **4, 6** | the drive goes on while many files are open, or one answer is missing |
| **5** | asks again when Google has had too many requests |
| **7** | every file is shown, also when two have the same name |
| **8** | nothing is deleted for good |
| **9** | files are read whole, and as they are now |
| **10** | files are saved whole or not at all |
| **11** | the folder in `/run/user` tells programs when a file could not be saved |
| **12** | and keeps a copy of it |
| **13** | an account without access to Drive is told what to do |
| **14** | the folder in `/run/user` no longer ends when many programs use one file at once |

| `patches/goa/` | |
| --- | --- |
| **1** | the sign-in asks for Drive only when it's on |
| **2** | off until the switch in Settings |

The switch is `settings/patches/0014`.

Patch 11 has to know when a program is done. The kernel tells gvfs about every copy of an open
file that is closed, and a shell makes several of one file (`{ a; b; } > file`), so to end the
upload at the first would cut files short. It ends when nobody has the file open for writing any more,
which `/proc` says (about 10 ms for each file).

## Beside Fedora's packages

Nothing of Fedora's is replaced:

| File | |
| --- | --- |
| `/usr/lib/lux-gvfs/` | the backend, the program for the folder in `/run/user`, the two gvfs libraries they were built with, and `run`, which starts all this |
| `/usr/lib/lux-goa/` | the accounts library |
| `/usr/lib/systemd/user/gvfs-daemon.service.d/lux-gvfs.conf` | starts gvfs through `run` |
| `/usr/local/share/dbus-1/services/org.gnome.OnlineAccounts.service` | starts the accounts service through `run`. D-Bus looks here first. Its unit has the name that `session/lux-session` stops at the end |

Settings starts itself through `run` too, since it signs in with the same library.

**When Fedora updates gvfs or GNOME Online Accounts** to another release, `run` sees it at the next
start and starts Fedora's own, without Google Drive and with Fedora's folder. Nothing
crashes, and other drives and accounts go on. The journal says so, the switch in Settings is gray and
says that an update of Lux brings it back, and files on the drive are where they were. A new build
with the new versions brings it back.

## Build and test

```sh
apps/build-google-drive.sh             # in the lux-settings toolbox, which also needs rest-devel
apps/tests/google-drive/run.sh         # every test, about 20 minutes
apps/tests/google-drive/run.sh save    # one group of them
```

**Never start this in your own session or in a toolbox, not even to look.** gvfs and GNOME
Online Accounts would find your own Google account, passwords and files there. `run.sh`
takes a container without a network, in which Google's names lead to the pretend one, with a
Windows and a WebDAV share beside it. Its image stands on `localhost/lux:latest` and takes about 1 GB
more.

To change a patch: unpack `build/google-drive/downloads/gvfs-*.tar.xz`, put the six files of
the merge request into `daemon/` as the script does, commit, `git am` the patches, change
them, and write them out with
`git format-patch --no-signature --zero-commit -N`.

**To update it,** when Fedora gets another gvfs or GNOME Online Accounts: move the version and checksum
in the script along, run it, and run the tests. It stops at a patch that doesn't fit exactly. **When
the merge request moves,** look at what it changed first: patches it has taken over go. When Fedora
ships Google Drive itself, all of this goes but patches 11 and 14, which are for every drive.

## Into the image

Not done yet. It belongs to `image/build.sh --preview-apps`, whose stages are on the branch
`lexz451/preview-apps`. What to add there:

1. **In `image/Containerfile`, a stage that builds it,** beside those of the other preview apps:

   ```dockerfile
   FROM registry.fedoraproject.org/fedora:${FEDORA} AS google-drive
   RUN --mount=type=cache,id=lux-dnf-preview,sharing=locked,target=/var/cache/libdnf5 \
       dnf install -y --setopt=install_weak_deps=False \
       git-core gcc meson gettext patch xz vala blueprint-compiler glib2-devel libsoup3-devel \
       json-glib-devel gnome-online-accounts-devel libsecret-devel gcr-devel fuse3-devel \
       gsettings-desktop-schemas-devel libadwaita-devel rest-devel keyutils-libs-devel dbus-devel \
       krb5-devel libxml2-devel
   WORKDIR /lux
   ENV CI=1
   COPY apps/build-google-drive.sh apps/
   COPY apps/google-drive apps/google-drive
   COPY apps/patches/google-drive apps/patches/google-drive
   COPY apps/patches/goa apps/patches/goa
   RUN apps/build-google-drive.sh
   ```

2. **In the stage `preview-apps`,** the files, and a check that Google Drive isn't left out from the
   start because Fedora has moved on:

   ```dockerfile
   COPY --from=google-drive /lux/apps/build/google-drive/out/usr /usr
   RUN /usr/lib/lux-gvfs/run --check
   ```

3. **In `.containerignore`,** `!apps/google-drive`, and on `main` also `!apps/build-google-drive.sh` and
   `!apps/patches`.
4. **In `image/check-copies.sh`,** the stage's name, and the folder `apps/google-drive`.

The switch in Settings shows only on an image that has these files. `gvfs-goa` and `gvfs-fuse`,
which it needs, are in every image already.

## Trying it with a real account

In a VM of the image, with the **spare Google account** first, about an hour. On
drive.google.com, put in a text file, a picture, a film of a few hundred MB, a Google Doc, a
folder with two files of the same name, and a folder "Trip" with a file "a".

Signing in:

1. Before turning it on, add the account. Google's page should not name Drive. In Files there is no
   drive. Then turn it on: the drive shows, and opening it says to add the account again.
2. Remove the account and add it again. Does Google's page say that GNOME wants to see, edit and
   delete all files on Drive, and does it let you go on? Someone else's account may be
   refused where yours isn't.
3. Open the drive in Files. Is all of it there, and both files of one name?

What failed before Lux's patches:

4. **Merge two folders.** Make a folder "Trip" at home with a file "b", copy it onto the drive, and
   choose Merge. On the web, "Trip" has "a" and "b".
5. **Move a Google Doc off.** Cut it and paste it in the home folder. It has to stay on the web.
6. **Move a file that was changed on the web.** With the drive open in Files, change the text file on
   the web so that it gets longer, then cut it here and paste it in the home folder. Is what you added in it?
7. **Many large files open.** Copy ten films off at once, and open a folder meanwhile. Does it open?
8. **Sleep and wake.** Suspend the machine for more than an hour with the drive open, then
   use it again. Once more in the middle of copying the film up: an error or the whole film,
   nothing between.
9. Move the folder with the two files of one name off the drive. Are both here, and both in the trash?

Saving:

10. Change the text file in Text Editor and save it twice. On the web, does it have three versions?
11. Open it in Text Editor, change it on the web, and save here. You should be asked.
12. Copy the film onto the drive and back. Is it the same (`sha256sum`)? This is the first time that
    the upload in pieces meets the real Google: if every larger save fails, it's this.
13. Copy the film up and switch the network off half way. Is there an error, and on the web
    nothing, or the old film?
14. The same in a terminal, with `mv film.mp4 /run/user/1000/gvfs/google-drive*/`. An error, and the
    film is still here.
15. Cut the picture and paste it in the home folder. On the web, is it in the trash?
16. Open a document from the drive in LibreOffice, change it and save it. Is it saved?
17. Copy a few hundred small files at once. Does Google slow it down, and does it go on?

Then use the same with your own account for some days, with files that are also elsewhere.
