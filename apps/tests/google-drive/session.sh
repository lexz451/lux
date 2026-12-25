#!/bin/bash
# Inside run.sh's container, as root: build, install, put the pretend Google in place and
# run test.py as a user of its own, whose session has a pretend account.
set -eu
[ -e /run/.containerenv ] && [ ! -e /run/.toolboxenv ] || { echo "only inside a throwaway container" >&2; exit 1; }
# Anything but the loopback device would be a way to the real Google.
[ "$(ls /sys/class/net)" = lo ] || { echo "this container has a network" >&2; exit 1; }
here=/lux/apps/tests/google-drive

variant=$([ -z "${PATCHES:-}" ] || cat "$PATCHES"/*.patch | sha256sum | cut -c1-8)
export BUILD=/lux/apps/build/google-drive/test$variant${SANITIZE:+-sanitize}
/lux/apps/build-google-drive.sh || { tail -40 "$BUILD"/*.log; exit 1; }
cp -r "$BUILD/out/usr/." /usr/
glib-compile-schemas /usr/share/glib-2.0/schemas
rm -f /etc/goa.conf

# Google's names lead here, with a certificate this container trusts.
mkdir -p /etc/fakedrive
cd /etc/fakedrive
{
    openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj "/CN=Pretend CA" -keyout ca.key -out ca.crt -addext basicConstraints=critical,CA:TRUE
    openssl req -newkey rsa:2048 -nodes -subj "/CN=www.googleapis.com" -keyout server.key -out server.csr
    echo 'subjectAltName=DNS:*.googleapis.com,DNS:accounts.google.com,DNS:*.googleusercontent.com' > names
    openssl x509 -req -in server.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 30 -extfile names -out server.crt
} 2> /dev/null
cat server.key server.crt > server.pem
cp ca.crt /etc/pki/ca-trust/source/anchors/pretend.crt
update-ca-trust
echo "127.0.0.1 www.googleapis.com oauth2.googleapis.com accounts.google.com drive-thirdparty.googleusercontent.com lh3.googleusercontent.com" >> /etc/hosts
# Google speaks HTTP/2, which breaks off an upload in another way than HTTP/1.1.
if [ -n "${HTTP1:-}" ]; then
    python3 -I "$here/fakedrive.py" 443 &
else
    python3 -I "$here/fakedrive.py" 444 &
    nghttpx --conf=/dev/null --frontend='127.0.0.1,443' --backend='127.0.0.1,444;;tls' --insecure \
        --errorlog-file=/dev/null /etc/fakedrive/server.key /etc/fakedrive/server.crt &
fi

id tester > /dev/null 2>&1 || useradd -m tester
uid=$(id -u tester)
install -d -o tester -m 700 "/run/user/$uid"
install -d -o tester /home/tester/.config /home/tester/.config/goa-1.0
cat > /home/tester/.config/goa-1.0/accounts.conf <<X
[Account account_1798179465_0]
Provider=google
Identity=tester@example.com
PresentationIdentity=tester@example.com
MailEnabled=false
CalendarEnabled=false
ContactsEnabled=false
FilesEnabled=true
X
chown -R tester: /home/tester/.config
# The password store has a token that ran out, so the first thing asked for is a new one.
# shellcheck disable=SC2016
exec setpriv --reuid tester --regid tester --init-groups env -i PATH=/usr/bin LANG=C.UTF-8 HOME=/home/tester \
    XDG_RUNTIME_DIR="/run/user/$uid" XDG_CURRENT_DESKTOP=Lux ${GVFS_DEBUG:+GVFS_DEBUG=$GVFS_DEBUG} \
    ASAN_OPTIONS=detect_leaks=0:log_path=/tmp/sanitizer UBSAN_OPTIONS=print_stacktrace=1:log_path=/tmp/sanitizer \
    dbus-run-session -- bash -c '
    printf test | gnome-keyring-daemon --unlock --components=secrets > /dev/null
    printf "%s" "{\"authorization_code\": <\"x\">, \"access_token\": <\"ya29.stale\">, \"refresh_token\": <\"1//fake\">, \"access_token_expires_at\": <int64 1>}" |
        secret-tool store --label="GOA google credentials for identity account_1798179465_0" \
            xdg:schema org.gnome.OnlineAccounts goa-identity google:gen13:account_1798179465_0
    exec python3 -I "$@"' session "$here/test.py" "$@" 2> /tmp/session.log
