# Google Drive in Files

A trial, built but not in the image yet, and switched off even there. With it, an account
from Settings > Online Accounts puts the drive in the sidebar of Files.

GNOME switched Google Drive off in GNOME 50: the library it stood on had nobody left. A
new backend for gvfs, the part of GNOME that mounts such things, is waiting in merge request 323
of GNOME/gvfs. `build-google-drive.sh` builds that at a fixed commit, for the gvfs release of
Fedora 45, with the patches in `patches/google-drive/`. It also builds the one library of GNOME
Online Accounts that decides whether Google accounts have "Files" (`patches/goa/`). The rest of
both stays Fedora's.

**No real account was tried with these patches.** All that is said here was seen with a pretend
Google (`tests/google-drive/`) or read in the code and in Google's documentation. Until Alex has
tried it with a real one (below), it stays off.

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
- **Changed on the web** since a program opened it: the save is refused, if the program
  says what it had read. Text Editor does, by the time of the
  change, so not within the same second. Others write a new version over it.
- **Google Docs, Sheets and Slides** can't be moved off, only copied: what arrives is an
  export (.docx, .xlsx, .pptx), not the document. The move leaves that export here, says
  why, and the document stays.
- **Two files of one name** are both there. Files shows both with their name; in a terminal
  the second is called "name - ID.txt".

## Limits

- **Programs that don't know gvfs** write through a folder in `/run/user`, and are told that
  all went well before the upload has ended. gvfs has no other way. So a copy stays here until
  then. If the upload fails, it goes to "Not saved on Google Drive" in the home folder, with a
  notification.
- **Such a program that is killed while it writes** leaves half a file as the new version: gvfs
  can't tell that from the end of a file. The old version is in Drive's history.
- **Changed on the web in the moment it is moved off:** the copy here is the version that was
  read, and the newer one is in Drive's trash.
- **What was changed on the web** shows when the folder is opened or asked for again, not by
  itself in an open window.
- **Adding to a file** (`>>`) and changing a part of one isn't possible: programs get an error.
- **A failed upload starts over.** There is no going on where it broke off.
- One request without an answer holds up only what asked for it. gvfs does ten things at a
  time for a drive: with ten of them waiting, the rest does, too.

## Build and test

```sh
apps/build-google-drive.sh             # in the lux-settings toolbox, which also needs rest-devel
apps/tests/google-drive/run.sh         # every test, about ten minutes
apps/tests/google-drive/run.sh save    # one group of them
```

**Never start this in your own session or in a toolbox, not even to look.** gvfs and GNOME
Online Accounts would find your own Google account, passwords and files there. `run.sh`
takes a container without a network, in which Google's names lead to the pretend one.
Its image stands on `localhost/lux:latest` and takes about 1 GB more.

To change a patch: unpack `build/google-drive/downloads/gvfs-*.tar.xz`, put the six files of
the merge request into `daemon/` as the script does, commit, `git am` the patches, change
them, and write them out with
`git format-patch --no-signature --zero-commit -N`.

When Fedora gets another gvfs or GNOME Online Accounts, move the version and checksum in the
script along, and run the tests. **When the merge request moves,** look at what it changed
first: patches it has taken over go. When Fedora ships Google Drive itself, all of this goes.

## Into the image

Not done yet: `image/Containerfile` was being worked on for the other trial apps. For
`image/build.sh --preview-apps`, these are the parts. They were tried on top of a Lux image, also
that the switch keeps it off, but that image was never started.

1. **A stage that builds it,** beside those of the other trial apps:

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
   COPY apps/patches/google-drive apps/patches/google-drive
   COPY apps/patches/goa apps/patches/goa
   RUN apps/build-google-drive.sh
   ```

2. **In the stage `preview-apps`,** the files, and a check that Fedora still has the releases
   they were built for: with another one, the library wouldn't fit the rest.

   ```dockerfile
   COPY --from=google-drive /lux/apps/build/google-drive/out/ /
   RUN [ "$(rpm -q --qf '%{VERSION} ' gvfs gnome-online-accounts-libs)" = "1.62.0 3.58.1 " ] && \
       glib-compile-schemas /usr/share/glib-2.0/schemas
   ```

3. **In `.containerignore`,** `!apps/build-google-drive.sh`, `!apps/patches/google-drive` and
   `!apps/patches/goa`.

The files are:

- `usr/lib/lux-gvfs/`: the backend and the two gvfs libraries it was built with
- `usr/share/gvfs/mounts/google.mount`, by which gvfs finds it
- `usr/share/glib-2.0/schemas/org.gnome.system.googledrive.gschema.xml`: the kinds of file
  that documents are exported as
- `usr/lib64/libgoa-backend-1.0.so.2.0.0`, in place of Fedora's. `goa-daemon` and Settings
  both load it. On an image nothing updates it but the next build.
- `etc/goa.conf`, which switches it off
- a license file

`gvfs-goa` and `gvfs-fuse`, which it needs, are in the image already.

**To switch it on** in a running image: `sudo sed -i s/files=false/files=true/ /etc/goa.conf`, log
out and in, then add the account. One that is there already has to be removed and added again:
it hasn't asked Google for the right to Drive.

## Trying it with a real account

In a VM of the image, with a **throwaway Google account** first, about half an hour. On
drive.google.com, put in a text file, a picture, a film of a few hundred MB, a Google Doc, and a
folder with two files of the same name.

1. Switch it on and add the account. Does Google's page say that GNOME wants to see, edit and
   delete all files on Drive, and does it let you go on? Someone else's account may be
   refused where yours isn't.
2. Open the drive in Files. Is all of it there, and both files of one name?
3. Change the text file in Text Editor and save it twice. On the web, does it have three versions?
4. Open the text file in Text Editor, change it on the web, and save here. You should be asked.
5. Copy the film onto the drive and back. Is it the same (`sha256sum`)? This is the first time that
   the upload in pieces meets the real Google: if every larger save fails, it's this.
6. Cut the picture and paste it in the home folder. On the web, is it in the trash?
7. Cut the Google Doc and paste it in the home folder. It has to stay on the web.
8. Move the folder with the two files off the drive. Are both here, and both in the trash?
9. Copy the film up and switch the network off half way. Is there an error, and on the web
   nothing, or the old film?
10. Suspend the machine for more than an hour with the drive open, then use it again.
11. Copy a few hundred small files at once. Does Google slow it down, and does it go on?

Then use the same with your own account for some days, with files that are also elsewhere.
