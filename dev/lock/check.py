"""The cases of dev/check-lock.sh, inside its container. Each has an account, a systemd, a
Wayfire without a monitor and a lock screen of its own, so they run side by side.

The desktop is all magenta: where a picture of a locked screen has some of it, it shows.
"""

import glob
import json
import os
import pwd
import shutil
import socket
import struct
import subprocess
import sys
import time
import zlib
from concurrent.futures import ThreadPoolExecutor, as_completed

REPO, *CHOSEN = sys.argv[1:]
OUT = "/out"
PASSWORD = "right-Pw7"
# Each session holds 8 inotify instances, which count towards the 128 of whoever runs this:
# with more at once, programs on their desktop would go without.
AT_ONCE = 3
CASES = {}
# The kernel's names for the keys of what is typed here.
SHIFTED = {"P": "p", "Z": "z", "Q": "q"}
KEYS = {"-": "MINUS", ".": "DOT"}


def case(function):
    CASES[function.__name__] = function
    return function


def run(*command, check=True, **more):
    return subprocess.run(command, check=check, capture_output=True, text=True, **more)


class Failed(Exception):
    pass


def install():
    """As session/install-dev.sh does, for everyone in here."""
    share = "/usr/local/share/lux"
    os.makedirs(f"{share}/lock", exist_ok=True)
    build = f"{REPO}/shell/target/debug"
    for program in (f"{build}/lux-locker", f"{build}/lux-shell", f"{REPO}/session/lux-lock",
                    f"{REPO}/apps/build/prefix/bin/lux-gtklock"):
        shutil.copy(program, "/usr/local/bin/")
    for file in [f"{REPO}/session/lock/lock.ui", f"{REPO}/shell/assets/wallpaper.jpg",
                 *glob.glob(f"{REPO}/theme/build/gtklock/*.css")]:
        shutil.copy(file, f"{share}/lock/")
    shutil.copytree(f"{REPO}/theme/build/accents", f"{share}/accents", dirs_exist_ok=True)
    shutil.copy(f"{REPO}/theme/build/gtk-4.0/gtk.css", share)
    shutil.copy(f"{REPO}/session/systemd/lux-lock.service", "/etc/systemd/user/")
    shutil.copy(f"{REPO}/session/systemd/lux-idle.service", "/etc/systemd/user/")
    run("rpm", "--install", "--nodeps", "--replacepkgs", *glob.glob(f"{OUT}/rpms/*.rpm"))
    shutil.copy(f"{OUT}/pam_test.so", "/usr/lib64/security/")
    with open("/etc/pam.d/gtklock", "w") as rules:
        rules.write("auth [success=done ignore=ignore default=die] pam_test.so\nauth include login\n")
    with open("/etc/pam.d/lux-finger-wait", "w") as rules:
        rules.write("auth required pam_test.so finger\n")
    # A sleep that isn't one. logind wants to write what puts a computer to sleep, which
    # this container can't: files of its own stand in for the kernel's.
    os.makedirs("/run/lock-power")
    for name, text in ("state", "freeze mem\n"), ("mem_sleep", "[s2idle]\n"):
        with open(f"/run/lock-power/{name}", "w") as file:
            file.write(text)
    run("mount", "--bind", "/run/lock-power", "/sys/power")
    os.makedirs("/etc/systemd/system/systemd-suspend.service.d", exist_ok=True)
    with open("/etc/systemd/system/systemd-suspend.service.d/test.conf", "w") as unit:
        unit.write("[Service]\nExecStart=\nExecStart=/usr/bin/touch /run/lock-test/slept\n")
    # The toolbox has no bus of its own.
    run("systemctl", "daemon-reload")
    run("systemctl", "enable", "--now", "dbus-broker.service", "dbus.socket")
    run("systemctl", "reset-failed")
    run("systemctl", "restart", "systemd-logind")


class Session:
    def __init__(self, name):
        self.name = name
        self.user = f"t-{name}"
        self.log = []
        run("useradd", "--create-home", "--comment", "Test Person", self.user)
        run("chpasswd", input=f"{self.user}:{PASSWORD}")
        self.uid = pwd.getpwnam(self.user).pw_uid
        self.home = f"/home/{self.user}"
        self.runtime = f"/run/user/{self.uid}"
        os.makedirs(f"/run/lock-test/{self.user}")
        os.chown(f"/run/lock-test/{self.user}", self.uid, -1)
        self.pam("")
        self.finger("absent")
        self.settings("new-lock-screen=1")
        run("loginctl", "enable-linger", self.user)
        self.wait("systemd", lambda: self.systemctl("is-system-running").stdout.strip() in ("running", "degraded"))
        self.wayfire()

    def do(self, *command, check=True, **more):
        env = ["env", "-C", self.home, f"XDG_RUNTIME_DIR={self.runtime}", "WAYLAND_DISPLAY=wayland-1",
               f"DBUS_SESSION_BUS_ADDRESS=unix:path={self.runtime}/bus", "LUX_SESSION=1", "HOME=" + self.home]
        return run("runuser", "-u", self.user, "--", *env, *command, check=check, **more)

    def systemctl(self, *command):
        return self.do("systemctl", "--user", *command, check=False)

    def write(self, path, text):
        folder = os.path.dirname(path)
        self.do("mkdir", "-p", folder)
        with open(path, "w") as file:
            file.write(text)
        os.chmod(path, 0o755)

    def pam(self, mode):
        self._mode("pam", mode)

    def finger(self, mode):
        self._mode("finger", mode)

    def _mode(self, what, mode):
        with open(f"/run/lock-test/{self.user}/{what}", "w") as file:
            file.write(mode)

    def settings(self, *lines):
        self.write(f"{self.home}/.config/lux/lock.ini", "[lock]\n" + "\n".join(lines) + "\n")

    def wayfire(self):
        with open(f"{REPO}/session/wayfire.ini") as file:
            lines, skip = [], False
            for line in file:
                if line.startswith("["):
                    skip = line.strip() == "[autostart]"
                if skip and not line.startswith("["):
                    continue
                if line.startswith("plugins = "):
                    # It has black behind every lock screen. Without it, one that is see-through shows
                    # the desktop, which this case is about.
                    if self.name == "look":
                        line = line.replace(" lux-unlock", "")
                    line = line.rstrip() + " stipc\nbackground_color = \\#FF00FFFF\n"
                if line.startswith("xwayland = "):
                    line = "xwayland = false\n"
                lines.append(line)
        lines.append("\n[output:HEADLESS-3]\nscale = 2\n")
        self.write(f"{self.home}/wayfire.ini", "".join(lines))
        self.systemctl("set-environment", "LUX_SESSION=1", "WAYLAND_DISPLAY=wayland-1", "XDG_CURRENT_DESKTOP=Lux",
                       "GSETTINGS_BACKEND=dconf")
        prefix = f"{REPO}/compositor/build/prefix"
        self.do("systemd-run", "--user", "--quiet", "--unit=wayfire", "--setenv=WLR_BACKENDS=headless",
                "--setenv=WLR_LIBINPUT_NO_DEVICES=1", "--setenv=WLR_HEADLESS_OUTPUTS=0", "--setenv=WLR_RENDERER_ALLOW_SOFTWARE=1",
                "--property=UnsetEnvironment=WAYLAND_DISPLAY", f"{prefix}/bin/wayfire", "-c",
                f"{self.home}/wayfire.ini")
        self.wait("Wayfire", lambda: glob.glob(f"{self.runtime}/wayfire-*.socket")
                  and os.path.exists(f"{self.runtime}/wayland-1"))
        self.first = self.plug()
        # Wayfire's own stands in until there's a screen.
        self.wait("the first screen", lambda: self.outputs() == [self.first])

    def outputs(self):
        return [output["name"] for output in self.ipc("window-rules/list-outputs")]

    def ipc(self, method, **data):
        with socket.socket(socket.AF_UNIX) as wayfire:
            wayfire.settimeout(5)
            wayfire.connect(glob.glob(f"{self.runtime}/wayfire-*.socket")[0])
            message = json.dumps({"method": method, "data": data}).encode()
            wayfire.sendall(struct.pack("<I", len(message)) + message)
            with wayfire.makefile("rb") as reply:
                reply = json.loads(reply.read(struct.unpack("<I", reply.read(4))[0]))
        if isinstance(reply, dict) and "error" in reply:
            raise Failed(f"{method}: {reply['error']}")
        return reply

    def plug(self, width=1920, height=1080):
        return self.ipc("wayfire/create-headless-output", width=width, height=height)["output"]["name"]

    def unplug(self, name):
        self.ipc("wayfire/destroy-headless-output", output=name)

    # What there is to see and to do.

    def wait(self, what, ready, seconds=12.0):
        start = time.monotonic()
        while not ready():
            if time.monotonic() > start + seconds:
                raise Failed(f"waited {seconds:.0f} s for {what}")
            time.sleep(0.03)
        return time.monotonic() - start

    def say(self, text):
        self.log.append(text)

    def check(self, what, true):
        if not true:
            raise Failed(what)
        self.say(what)

    def picture(self, output=None, keep=None):
        where = ["-o", output] if output else []
        if keep:
            with open(f"{OUT}/{self.name}-{keep}.png", "wb") as file:
                file.write(self.grim(*where, "-t", "png"))
        data = self.grim(*where, "-t", "ppm")
        header, size, _, pixels = data.split(b"\n", 3)
        width, height = map(int, size.split())
        return width, height, pixels

    def grim(self, *how):
        for _ in range(20):
            env = ["env", f"XDG_RUNTIME_DIR={self.runtime}", "WAYLAND_DISPLAY=wayland-1"]
            shot = subprocess.run(["runuser", "-u", self.user, "--", *env, "timeout", "5", "grim", *how, "-"], capture_output=True)
            if shot.returncode == 0:
                return shot.stdout
            # A screen that comes or goes just then.
            time.sleep(0.05)
        raise Failed("no picture: " + shot.stderr.decode())

    def desktop_shows(self, output=None):
        """How much of it, in percent. Without a name, on the screen that shows the most.

        Also through something: over any gray, magenta adds as much red and blue as it shines
        through, and no green. The wallpaper has up to 36 more of both than of green, so it's
        noticed from about a fifth on.
        """
        if not output:
            return max((self.desktop_shows(name) for name in self.outputs()), default=0)
        width, height, pixels = self.picture(output)
        some = range(0, len(pixels) - 2, 3 * 37)
        shows = sum(min(pixels[at], pixels[at + 2]) - pixels[at + 1] > 40 for at in some)
        return 100 * shows / len(some)

    def main_pid(self):
        return int(self.systemctl("show", "-P", "MainPID", "lux-lock").stdout or 0)

    def locker(self):
        try:
            with open(f"/proc/{self.main_pid()}/comm") as file:
                return file.read().strip()
        except OSError:
            return ""

    def active(self):
        return self.systemctl("is-active", "lux-lock").stdout.strip()

    def lock(self, by="lux-locker"):
        start = time.monotonic()
        self.do("lux-lock", "--wait")
        took = time.monotonic() - start
        self.check(f"{by} locks", self.locker() == by)
        self.check("the desktop is covered", self.desktop_shows() == 0)
        return took

    def captures(self):
        return self.do("timeout", "2", "grim", "/dev/null", check=False).returncode == 0

    def type(self, text="", *keys, held=()):
        """Real keys, as a keyboard sends them: the text, then keys by their names."""
        for name in held:
            self.key(name, True)
        for letter in text:
            shift = letter in SHIFTED
            if shift:
                self.key("LEFTSHIFT", True)
            self.press(KEYS.get(letter, SHIFTED.get(letter, letter).upper()))
            if shift:
                self.key("LEFTSHIFT", False)
        for name in keys:
            self.press(name)
        for name in held:
            self.key(name, False)

    def press(self, name):
        self.key(name, True)
        self.key(name, False)

    def key(self, name, down):
        self.ipc("stipc/feed_key", key=f"KEY_{name}", state=down)

    def click(self, x, y, button="BTN_LEFT"):
        self.ipc("stipc/move_cursor", x=x, y=y)
        self.ipc("stipc/feed_button", combo=button, mode="full")

    def attempt(self, password, seconds=8.0):
        """Type it and wait until PAM is done."""
        self.type(password, "ENTER")
        end = time.monotonic() + 1
        while not self.checking() and time.monotonic() < end:
            pass
        self.wait("PAM", lambda: not self.checking(), seconds)
        time.sleep(0.2)

    def checking(self):
        return run("pgrep", "-u", self.user, "-f", "check-password gtklock", check=False).stdout.split()

    def still_locked(self, why):
        self.check(f"still locked: {why}", self.active() == "active" and self.desktop_shows() == 0)

    def unlocks(self, how=PASSWORD):
        if how:
            self.type(how, "ENTER")
        self.wait("unlocking", lambda: self.active() == "inactive")
        self.wait("the desktop", lambda: all(self.desktop_shows(name) > 99 for name in self.outputs()), 3)
        self.check("unlocked, and the desktop is back", True)

    def journal(self):
        return run("journalctl", "--no-pager", f"_UID={self.uid}").stdout


@case
def password(it):
    it.say(f"locked in {it.lock():.2f} s")
    it.picture(keep="locked")
    for wrong in ("wrong-pw-1", "wrong-pw-2", "wrong-pw-3"):
        it.attempt(wrong)
        it.still_locked(wrong)
    it.picture(keep="wrong")
    it.attempt("")
    it.still_locked("an empty one")
    # The start of the next one goes into the same field.
    it.type("abc", "ESC")
    it.unlocks()
    journal = it.journal()
    it.check("no password in the log", PASSWORD not in journal and "wrong-pw" not in journal)


@case
def memory(it):
    """What was typed isn't in the locker's memory afterwards."""
    it.lock()
    for _ in range(3):
        it.attempt("Zebra-Quartz-91")
    pid, found = it.main_pid(), 0
    with open(f"/proc/{pid}/maps") as maps, open(f"/proc/{pid}/mem", "rb", 0) as memory:
        for line in maps:
            place, rights, *_ = line.split()
            if not rights.startswith("rw"):
                continue
            start, end = (int(part, 16) for part in place.split("-"))
            try:
                memory.seek(start)
                found += memory.read(end - start).count(b"Zebra-Quartz-91")
            except (OSError, ValueError):
                pass
    it.say(f"copies of the password found: {found}")
    it.check("no copy of the password in memory", found == 0)
    # gdb and the like, by another program of the same user.
    peek = it.do("cat", f"/proc/{pid}/environ", check=False)
    it.check("no other program of the user may look", peek.returncode != 0)
    it.unlocks()


@case
def broken_pam(it):
    it.lock()
    for mode in ("crash", "segfault", "exit", "print"):
        it.pam(mode)
        it.attempt(PASSWORD)
        it.still_locked(f"a module that does this: {mode}")
    it.picture(keep="crashed")
    it.pam("")
    it.unlocks()
    it.check("no crash of the locker itself", it.systemctl("show", "-P", "NRestarts", "lux-lock").stdout.strip() == "0")


@case
def hung_pam(it):
    it.lock()
    it.pam("hang")
    start = time.monotonic()
    it.attempt(PASSWORD, 60)
    it.say(f"given up after {time.monotonic() - start:.0f} s")
    it.still_locked("a module that hangs")
    it.picture(keep="given-up")
    it.pam("")
    it.unlocks()


@case
def code(it):
    """PAM asks for a second thing."""
    it.pam("code")
    it.lock()
    def ask():
        it.type(PASSWORD, "ENTER")
        time.sleep(0.7)

    ask()
    it.picture(keep="question")
    it.type("9999", "ENTER")
    time.sleep(3)
    it.still_locked("a wrong code")
    ask()
    it.type("12", "ESC")
    time.sleep(0.3)
    it.still_locked("Escape at the question")
    ask()
    it.unlocks("1234")


def takes_over(it, signal, by):
    """End the locker, and see that nothing shows until the next one is there."""
    old = it.main_pid()
    os.kill(old, signal)
    most, pictures, end = 0, 1, time.monotonic() + 15
    while it.main_pid() in (0, old) or it.active() != "active":
        if time.monotonic() > end:
            raise Failed("no other locker came")
        most = max(most, it.desktop_shows())
        pictures += 1
    for _ in range(8):
        most = max(most, it.desktop_shows())
        pictures += 1
    # One after another: what shows only between two of them isn't seen.
    it.check(f"the desktop is in none of {pictures} pictures after signal {signal}", most == 0)
    it.check(f"{by} takes over", it.locker() == by)


@case
def kill(it):
    it.lock()
    takes_over(it, 9, "lux-gtklock")
    it.picture(keep="gtklock-after-crash")
    it.attempt("wrong-pw")
    time.sleep(3)
    it.still_locked("a wrong password there")
    it.unlocks()
    it.lock()
    takes_over(it, 15, "lux-gtklock")
    takes_over(it, 9, "gtklock")
    it.unlocks()
    it.say(f"locked again in {it.lock():.2f} s, by the first one")
    it.unlocks()


@case
def missing(it):
    """lux-locker can't start, and gtklock is the default."""
    it.write(f"{it.home}/bin/lux-locker", "#!/bin/sh\nexit 127\n")
    it.systemctl("set-environment", f"PATH={it.home}/bin:/usr/local/bin:/usr/bin")
    it.lock(by="lux-gtklock")
    it.unlocks()
    it.systemctl("set-environment", "PATH=/usr/local/bin:/usr/bin")
    it.settings("on-mains=600")
    it.lock(by="lux-gtklock")
    it.unlocks()
    # Only this one is there, and it crashes: better that one again than none.
    it.settings("new-lock-screen=1")
    os.makedirs(f"{it.home}/only")
    for program in ("/usr/local/bin/lux-locker", "/usr/local/bin/lux-lock"):
        shutil.copy(program, f"{it.home}/only/")
    for program in ("sh", "systemctl", "sed", "tail", "readlink", "dirname", "env"):
        os.symlink(f"/usr/bin/{program}", f"{it.home}/only/{program}")
    it.systemctl("set-environment", f"PATH={it.home}/only")
    it.systemctl("start", "lux-lock")
    it.check("lux-locker locks", it.locker() == "lux-locker")
    takes_over(it, 9, "lux-locker")
    it.unlocks()


@case
def screens(it):
    second = it.plug(2560, 1440)
    it.lock()
    for output in (it.first, second):
        it.check(f"{output} is covered", it.desktop_shows(output) == 0)
    # Half of the password on one, the rest on the other.
    it.type(PASSWORD[:4])
    time.sleep(0.2)
    it.unplug(second)
    time.sleep(0.5)
    it.still_locked("a screen unplugged")
    third = it.plug(1280, 800)
    time.sleep(0.7)
    it.picture(keep="half-typed")
    it.check("the new screen is covered", it.desktop_shows(third) == 0)
    it.unlocks(PASSWORD[4:])

    it.lock()
    it.type(PASSWORD[:4])
    time.sleep(0.2)
    for output in (it.first, third):
        it.unplug(output)
    time.sleep(1)
    it.check("it runs on without any screen", it.active() == "active")
    last = it.plug()
    time.sleep(0.7)
    it.check("the one that came back is covered", it.desktop_shows(last) == 0)
    it.picture(keep="came-back")
    it.unlocks(PASSWORD[4:])


@case
def flicker(it):
    """A monitor that drops off and comes back, many times, also while PAM works."""
    it.lock()
    name = it.first
    for round_ in range(15):
        if round_ % 5 == 2:
            it.type("wrong-pw", "ENTER")
        it.unplug(name)
        time.sleep(0.02 * (round_ % 4))
        name = it.plug(1920 - round_ * 16, 1080)
        time.sleep(0.03 * (round_ % 3))
    time.sleep(1)
    it.wait("PAM", lambda: not it.checking())
    it.still_locked("15 times unplugged")
    it.check("it's the same locker", it.locker() == "lux-locker")
    it.type("", "ESC")
    it.unlocks()


@case
def no_finger(it):
    """No reader; one that crashes; one that hangs. The password works each time."""
    for mode in ("absent", "crash", "hang"):
        it.finger(mode)
        it.lock()
        time.sleep(1)
        it.attempt("wrong-pw")
        it.still_locked(f"a reader that does this: {mode}")
        start = time.monotonic()
        it.unlocks()
        it.say(f"in {time.monotonic() - start:.1f} s")


@case
def finger(it):
    it.finger("nobody")
    it.lock()
    time.sleep(1)
    it.picture(keep="waits")
    it.attempt("wrong-pw")
    it.still_locked("a wrong password while the reader waits")
    it.unlocks()
    time.sleep(0.5)
    left = run("pgrep", "-u", it.user, "-f", "check-password", check=False).stdout
    it.check("nothing holds on to the reader", not left)

    it.finger("refuse")
    it.lock()
    time.sleep(9)
    it.picture(keep="too-many")
    it.still_locked("five wrong fingers")
    left = run("pgrep", "-u", it.user, "-f", "check-password", check=False).stdout
    it.check("the reader isn't asked again", not left)
    it.finger("accept")
    it.attempt("wrong-pw")
    time.sleep(1.5)
    it.still_locked("the right finger, too late")
    it.unlocks()

    it.lock()
    it.unlocks(None)
    it.say("the right finger unlocks")


@case
def signals(it):
    it.lock()
    it.do("lux-lock", "--unlock")
    it.unlocks(None)
    # Before the compositor says that it's locked: it must not end as if unlocked.
    for wait in (0.02, 0.1, 0.2, 0.3):
        it.systemctl("start", "--no-block", "lux-lock")
        it.wait("a process", lambda: it.main_pid() > 0)
        time.sleep(wait)
        it.do("lux-lock", "--unlock", check=False)
        time.sleep(2)
        if it.active() == "active":
            it.still_locked(f"told to unlock after {wait} s")
            it.unlocks()
        else:
            it.check(f"unlocked after {wait} s", it.active() == "inactive" and it.desktop_shows() > 99)


@case
def frozen(it):
    """A locker that hangs is replaced."""
    it.lock()
    time.sleep(1)
    old = it.main_pid()
    os.kill(old, 19)
    it.say(f"replaced after {it.wait('another one', lambda: it.main_pid() not in (0, old), 50):.0f} s")
    it.wait("the lock", lambda: it.active() == "active")
    it.check("lux-gtklock takes over", it.locker() == "lux-gtklock")
    it.still_locked("a locker that hung")
    it.unlocks()


@case
def keys(it):
    """Nothing opens a menu or takes the keyboard from the field."""
    it.lock()
    ctrl, shift = "LEFTCTRL", "LEFTSHIFT"
    for held, key in (((ctrl, shift), "D"), ((ctrl, shift), "I"), ((ctrl,), "DOT"), ((shift,), "F10"), ((), "MENU"),
                      ((), "COMPOSE"), ((), "TAB"), ((), "TAB")):
        it.type("", key, held=held)
    for button in ("BTN_RIGHT", "BTN_LEFT", "BTN_MIDDLE"):
        it.click(960, 797, button)
    time.sleep(1)
    it.picture(keep="after-keys")
    it.type("", "ESC")
    it.type(PASSWORD)
    time.sleep(0.3)
    # The button, instead of Enter.
    it.click(1062, 797)
    it.unlocks(None)
    it.check("no window was opened", "non-lock surface" not in it.journal())


@case
def sleep(it):
    """swayidle locks when idle and before the computer sleeps."""
    it.settings("new-lock-screen=1", "on-mains=2", "on-battery=2", "screen-off=2")
    it.systemctl("start", "lux-idle")
    it.wait("the lock when idle", lambda: it.active() == "active", 8)
    it.check("lux-locker locks", it.locker() == "lux-locker")
    time.sleep(3)
    # Nothing can be captured of a screen that is off.
    it.check("the screen is off", not it.captures())
    it.type("x", "ESC")
    it.wait("the screen, on again", it.captures, 3)
    it.unlocks()
    it.settings("new-lock-screen=1", "on-mains=0", "on-battery=0")
    it.systemctl("restart", "lux-idle")
    time.sleep(1)
    sleep = run("busctl", "call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager",
        "Suspend", "b", "false", check=False)
    if sleep.returncode:
        raise Failed(f"no sleep: {sleep.stderr}")
    it.wait("the sleep", lambda: os.path.exists("/run/lock-test/slept"), 12)
    slept = os.stat("/run/lock-test/slept").st_mtime
    locked = int(it.systemctl("show", "-P", "ActiveEnterTimestampMonotonic", "lux-lock").stdout) / 1e6
    locked += time.time() - time.monotonic()
    it.check(f"locked {slept - locked:.2f} s before the sleep", it.active() == "active" and slept > locked)
    it.still_locked("after the sleep")
    it.unlocks()


@case
def look(it):
    """Pictures: with the user's wallpaper, at scale 1 and 2, and the hints."""
    folder = f"{it.home}/.local/share/lux/lock"
    it.do("mkdir", "-p", folder)
    shutil.copy(f"{REPO}/shell/assets/wallpaper.jpg", f"{folder}/picture.jpg")
    it.write(f"{folder}/veil", "30\n")
    # As with see-through windows, and worse.
    it.write(f"{it.home}/.config/gtk-4.0/gtk.css", "window, #password { background: transparent; }\n")
    it.do("gsettings", "set", "org.gnome.desktop.interface", "accent-color", "purple")
    it.do("gsettings", "set", "org.gnome.desktop.input-sources", "sources", "[('xkb','us'),('xkb','es')]")
    # Until dconf has written it.
    time.sleep(0.5)
    it.finger("nobody")
    second = it.plug(2880, 1800)
    # Not lock(), which looks at once: without lux-unlock the desktop is there until the
    # locker has drawn.
    it.do("lux-lock", "--wait")
    time.sleep(1.5)
    it.type("abcdef")
    time.sleep(0.3)
    it.still_locked("nothing shines through, with the user's own transparent style")
    it.picture(it.first, keep="scale-1")
    it.picture(second, keep="scale-2")
    it.type("", "ESC", "CAPSLOCK")
    time.sleep(0.3)
    it.picture(second, keep="caps-lock")
    it.type("", "CAPSLOCK")
    it.unlocks()


@case
def wallpaper(it):
    """The user's own comes out of black: never Lux's first, which has blue in it."""
    folder = f"{it.home}/.local/share/lux/lock"
    it.do("mkdir", "-p", folder)
    # All green, as a PNG: what is in the file counts, not its name.
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = (b"\0" + b"\0\xff\0" * 1600) * 1000
    with open(f"{folder}/picture.jpg", "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 1600, 1000, 8, 2, 0, 0, 0))
                   + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
    it.write(f"{folder}/veil", "20\n")
    it.do("lux-lock")
    blue, seen, end = 0, [], time.monotonic() + 4
    while time.monotonic() < end and seen[-3:] != [204] * 3:
        width, height, pixels = it.picture(it.first)
        # At the left edge, where there is no text.
        spots = [pixels[at:at + 3] for at in (3 * width * y + 30 for y in range(100, height - 100, 20))]
        if any(red > 100 for red, _, _ in spots):
            continue  # The desktop: it isn't locked yet.
        blue = max(blue, *(spot[2] for spot in spots))
        seen.append(max(spot[1] for spot in spots))
    it.say(f"green, picture by picture: {seen}")
    it.check("the user's wallpaper is there", seen[-3:] == [204] * 3)
    it.check(f"nothing of Lux's before it (blue: {blue})", blue < 6)
    it.unlocks()


HUNG = """
from gi.repository import Gio, GLib
xml = "<node><interface name='org.a11y.Bus'><method name='GetAddress'><arg type='s' direction='out'/></method></interface></node>"
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
bus.register_object("/org/a11y/bus", Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0], lambda *_: print("asked", flush=True), None, None)
Gio.bus_own_name_on_connection(bus, "org.a11y.Bus", Gio.BusNameOwnerFlags.REPLACE, None, None)
GLib.MainLoop().run()
"""


@case
def readers(it):
    """The screen readers' bus works, is missing, or one of its two parts never answers, which GTK would wait for."""
    without = lambda: it.journal().count("starting without screen readers")
    both = ("lux-locker", "new-lock-screen=1"), ("lux-gtklock", "new-lock-screen=0")
    for by, chosen in both:
        it.settings(chosen)
        it.say(f"it works: locked in {it.lock(by=by):.2f} s")
        it.unlocks()
    it.check("with screen readers", without() == 0)

    # The bus behind the address, a child of the program that gives it, and which still answers.
    unit = "at-spi-dbus-bus.service"
    main = it.systemctl("show", "-P", "MainPID", unit).stdout.strip()
    group = it.systemctl("show", "-P", "ControlGroup", unit).stdout.strip()
    behind = [pid for pid in open(f"/sys/fs/cgroup{group}/cgroup.procs").read().split() if pid != main]
    it.check("there is a bus behind the address", main != "0" and behind)
    for pid in behind:
        os.kill(int(pid), 19)
    for by, chosen in both:
        it.settings(chosen)
        it.say(f"the bus behind it hangs: locked in {it.lock(by=by):.2f} s")
        it.check("at the first try", it.systemctl("show", "-P", "NRestarts", "lux-lock").stdout.strip() == "0")
        it.unlocks()
    it.check("without screen readers", without() == 2)

    it.systemctl("mask", "--runtime", "--now", unit)
    for by, chosen in both:
        it.settings(chosen)
        it.say(f"it's missing: locked in {it.lock(by=by):.2f} s")
        it.unlocks()
    it.check("an error is an answer", without() == 2)

    it.write(f"{it.home}/hung.py", HUNG)
    it.do("systemd-run", "--user", "--quiet", "--unit=hung", "python3", f"{it.home}/hung.py")
    time.sleep(1.5)
    for by, chosen in both:
        it.settings(chosen)
        it.say(f"it hangs: locked in {it.lock(by=by):.2f} s")
        it.check("at the first try", it.systemctl("show", "-P", "NRestarts", "lux-lock").stdout.strip() == "0")
        takes_over(it, 9, "lux-gtklock")
        it.unlocks()
    it.check("without screen readers", without() == 6)
    it.check("it was asked", "asked" in it.journal())


@case
def fingers(it):
    """Five are refused, wherever they were asked for: also after Enter on the empty field."""
    it.pam("enter")
    refused = f"/run/lock-test/{it.user}/refused"
    count = lambda: sum(1 for _ in open(refused)) if os.path.exists(refused) else 0
    for how, keys in ("Enter", ("ENTER",)), ("Enter, ended by a key after each", ("ENTER", "X", "ESC")):
        it.finger("refuse")
        if os.path.exists(refused):
            os.remove(refused)
        it.lock()
        last, since = 0, time.monotonic()
        # Until no more are asked for.
        while time.monotonic() < since + 4 and last < 12:
            before = count()
            if before != last:
                last, since = before, time.monotonic()
            it.type("", keys[0])
            if keys[1:]:
                until = time.monotonic() + 1
                while count() == before and time.monotonic() < until:
                    pass
                it.type("", *keys[1:])
            time.sleep(0.05)
        it.say(f"{how}: {count()} refused")
        it.check("not more than five", 1 < count() <= 5)
        it.finger("accept")
        for _ in range(20):
            it.type("", "ENTER")
            time.sleep(0.1)
        it.still_locked("the right finger, too late")
        it.type("", "ESC")
        it.unlocks()


@case
def typing(it):
    """What is typed stays, and nobody can read what was copied before."""
    it.lock()
    for key, held in ("TAB", ("LEFTSHIFT",)), ("TAB", ()):
        it.type(PASSWORD[:4])
        it.type("", key, held=held)
        it.unlocks(PASSWORD[4:])
        it.say(f"{'+'.join((*held, key))} in the middle")
        it.lock()
    it.unlocks()

    def copy(text):
        it.systemctl("stop", "clipboard")
        it.do("systemd-run", "--user", "--quiet", "--collect", "--unit=clipboard", "wl-copy", "--foreground", text)
        time.sleep(0.5)

    pasting = ("V", ("LEFTCTRL",)), ("INSERT", ("LEFTSHIFT",)), ("PASTE", ())
    # It works where nobody sees it.
    copy(PASSWORD)
    for key, held in pasting:
        it.lock()
        it.type("", key, held=held)
        time.sleep(0.3)
        it.type("", "ENTER")
        it.unlocks(None)
        it.say(f"{'+'.join((*held, key))} pastes the password")
    # The code is wrong with anything before it: so nothing was pasted.
    copy("0")
    it.pam("code")
    for key, held in pasting:
        it.lock()
        it.type(PASSWORD, "ENTER")
        time.sleep(0.7)
        it.type("", key, held=held)
        time.sleep(0.3)
        it.picture(keep="paste")
        it.unlocks("1234")
        it.say(f"{'+'.join((*held, key))} does nothing where the text shows")


@case
def nested(it):
    """--nested with another display's name than the one it's started in."""
    for own, named in ("wayland-0", "wayland-1"), ("", "wayland-1"):
        refused = it.do("env", "-u", "LUX_SESSION", "LUX_NESTED=1", f"WAYLAND_DISPLAY={own}", "timeout", "5",
                        "lux-locker", "--nested", named, check=False)
        it.check(f"started in '{own}', it doesn't lock {named}", refused.returncode == 2 and it.desktop_shows() > 99)
    # Its own, which here is the session's.
    it.do("systemd-run", "--user", "--quiet", "--unit=own", "env", "-u", "LUX_SESSION", "LUX_NESTED=1",
          "lux-locker", "--nested", "wayland-1")
    it.wait("the lock", lambda: it.desktop_shows() == 0, 5)
    it.type(PASSWORD, "ENTER")
    it.wait("the desktop", lambda: it.desktop_shows() > 99, 5)
    it.check("it locks its own, and the password unlocks", True)


def one(name):
    start = time.monotonic()
    try:
        session = Session(name)
    except Exception as err:
        with open(f"{OUT}/{name}.log", "w") as file:
            file.write(run("journalctl", "--no-pager").stdout)
        return name, f"FAILED to start: {err}", [getattr(err, "stderr", "") or ""], 0
    try:
        CASES[name](session)
        result = "ok"
    except Exception as err:
        result = f"FAILED: {err}"
        try:
            session.picture(keep="failed")
        except Exception:
            pass
    with open(f"{OUT}/{name}.log", "w") as file:
        file.write(session.journal())
    run("loginctl", "disable-linger", session.user, check=False)
    run("systemctl", "stop", f"user@{session.uid}", check=False)
    return name, result, session.log, time.monotonic() - start


def main():
    unknown = set(CHOSEN) - set(CASES)
    if unknown:
        sys.exit(f"no such case: {', '.join(unknown)}; there are {', '.join(CASES)}")
    install()
    failed = 0
    # The longest ones first.
    chosen = sorted(CHOSEN or CASES, key=lambda name: name not in ("hung_pam", "frozen", "fingers", "finger", "readers"))
    with ThreadPoolExecutor(AT_ONCE) as pool:
        for done in as_completed([pool.submit(one, name) for name in chosen]):
            name, result, log, took = done.result()
            failed += result != "ok"
            print(f"{name}: {result} ({took:.0f} s)", *(f"    {line}" for line in log), sep="\n", flush=True)
    print(f"{len(chosen) - failed} of {len(chosen)} passed")
    sys.exit(failed > 0)


main()
