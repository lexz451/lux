#!/bin/sh
# Build the apps on trial (README.md, google-drive.md) for the luxdev user: Din, Penguin
# Mail, Kiwi Weather and Google Drive in Files, and lux-events against the host's
# Evolution Data Server. session/install-dev.sh puts them into luxdev's home when they
# are here, and takes them out again when this folder is gone:
#
#   apps/build-luxdev.sh           # into apps/build/luxdev
#   rm -r apps/build/luxdev        # and session/install-dev.sh: without them again
#
# Starts none of them: luxdev has accounts, passwords and files of its own, you don't
# want them to find yours. They need packages on the host (README.md).
set -eu
cd "$(dirname "$0")"

./build-din.sh --luxdev
./build-kiwi.sh
./build-penguin.sh
./build-google-drive.sh --luxdev
# lux-dev has an older Fedora than the host, with another release of Evolution Data
# Server. lux-settings has the host's.
toolbox run -c lux-settings env CARGO_TARGET_DIR="$PWD/../shell/target/events" CARGO_PROFILE_RELEASE_STRIP=true \
    sh -c 'cd ../shell && /usr/bin/cargo build --release --locked --quiet --bin lux-events'

out=build/luxdev
home=home/luxdev/.local
rm -rf "$out"
# local goes into ~/.local; skel into the home, only what isn't there yet.
mkdir -p "$out/local/bin" "$out/skel"
cp -r build/din/luxdev/$home/. build/kiwi/prefix/. build/penguin/prefix/. \
    build/google-drive/luxdev/out/$home/. "$out/local/"
cp ../shell/target/events/release/lux-events "$out/local/bin/"
cp -r penguin-skel/. kiwi-skel/. "$out/skel/"
# As image/stage/lux-image-apps does: after a crash of the calendar service, the
# one for reminders would go on without any.
mkdir -p "$out/local/share/systemd/user/evolution-calendar-factory.service.d"
cat > "$out/local/share/systemd/user/evolution-calendar-factory.service.d/lux.conf" <<'EOF'
[Service]
ExecStopPost=/bin/sh -c '[ "$$SERVICE_RESULT" = success ] || systemctl --user --no-block try-restart evolution-alarm-notify.service'
EOF
# install-dev.sh makes these again from all that is in the folder.
rm -f "$out/local/share/glib-2.0/schemas/gschemas.compiled" \
    "$out/local/share/applications/mimeinfo.cache" "$out/local/share/icons/hicolor/icon-theme.cache"
echo "built: apps/$out"
