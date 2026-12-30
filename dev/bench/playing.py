"""The screen stays on while someone plays with a gamepad or a guitar (shell/src/bridge/playing):
a lux-bridge of its own with a made-up gamepad, and a PipeWire of its own with a made-up
interface. No real device is opened: WirePlumber runs without its hardware parts.

usage: dev/bench.sh --shell DIR --run python3 dev/bench/playing.py DIR

DIR has the shell's programs, shell/target/debug for one. About 30 seconds.
"""

import array
import math
import os
import queue
import struct
import subprocess
import sys
import threading
import time
import wave

SHELL = os.path.realpath(sys.argv[1])
RUN = os.environ["XDG_RUNTIME_DIR"]
CONFIG = os.environ["XDG_CONFIG_HOME"]
assert RUN.startswith("/tmp/") and "/tmp/" in os.environ["DBUS_SESSION_BUS_ADDRESS"], "not in dev/bench.sh"
os.environ.update(PIPEWIRE_RUNTIME_DIR=RUN)
for name in ("PIPEWIRE_REMOTE", "PIPEWIRE_CONFIG_DIR", "WIREPLUMBER_CONFIG_DIR"):
    os.environ.pop(name, None)
INPUT = f"{RUN}/input"
RATE = 48000
failed = []
running = []


def check(what, good):
    print(("ok      " if good else "FAILED  ") + what, flush=True)
    if not good:
        failed.append(what)


def start(*command, **more):
    process = subprocess.Popen(command, stderr=subprocess.DEVNULL, **more)
    running.append(process)
    return process


def stop(*processes):
    for process in processes:
        process.terminate()
        process.wait(10)
        running.remove(process)


def output(*command):
    return subprocess.run(command, capture_output=True, text=True, timeout=10).stdout


def until(good, seconds=8):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if good():
            return True
        time.sleep(0.1)
    return False


def sound_file(name, loud):
    """Ten seconds of a low string, as loud as `loud` says at each moment."""
    samples = array.array("h", (int(32767 * loud(n / RATE) * math.sin(n / RATE * 110 * math.tau))
                                for n in range(10 * RATE)))
    with wave.open(f"{RUN}/{name}.wav", "wb") as file:
        file.setparams((1, 2, RATE, 0, "NONE", ""))
        file.writeframes(samples.tobytes())


def start_sound():
    server = start("pipewire", stdout=subprocess.DEVNULL)
    assert until(lambda: "interface" in output("pw-cli", "ls", "Node")), "no PipeWire"
    manager = start("wireplumber", "-p", "policy", stdout=subprocess.DEVNULL)
    assert until(lambda: "WirePlumber" in output("pw-cli", "ls", "Client")), "no WirePlumber"
    return manager, server


def play(name):
    """Into the interface, as a guitar's cable would."""
    player = start("pw-cat", "-p", "-P", "{node.name=guitar}", "--target", "0", f"{RUN}/{name}.wav")
    assert until(lambda: "guitar:output" in output("pw-link", "-o")), "nothing plays"
    source = next(line for line in output("pw-link", "-o").splitlines() if line.startswith("guitar:output"))
    target = next(line for line in output("pw-link", "-i").splitlines() if line.startswith("interface:"))
    subprocess.run(["pw-link", source, target], check=True)
    return player


def record():
    recorder = start("pw-cat", "-r", "-P", "{node.name=amplifier}", "--target", "interface", f"{RUN}/record.wav")
    assert until(lambda: "interface:" in links("amplifier")), "nothing records"
    return recorder


def links(name):
    """What goes into this program."""
    lines, inside = [], False
    for line in output("pw-link", "-l").splitlines():
        if not line.startswith(" "):
            inside = line.startswith(name + ":")
        elif inside and "|<-" in line:
            lines.append(line)
    return "\n".join(lines)


class Bridge:
    def __init__(self):
        self.process = start(f"{SHELL}/lux-bridge", env={**os.environ, "LUX_TEST_PLAYING": INPUT},
                             stdout=subprocess.PIPE, text=True)
        self.lines = queue.Queue()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            if line.startswith("playing: "):
                self.lines.put(line.strip().removeprefix("playing: "))

    def says(self, seconds):
        """The next line, or None."""
        try:
            return self.lines.get(timeout=seconds)
        except queue.Empty:
            return None


def touch_mouse(bridge):
    """The watch ends, and starts anew a second later."""
    subprocess.run(["wlrctl", "pointer", "move", "5", "5"], check=True)
    time.sleep(0.3)
    while bridge.says(0.05):
        pass


class Gamepad:
    """A pipe, to which the kernel's events are written."""

    def __init__(self, number):
        os.mkfifo(f"{INPUT}/js{number}")
        self.pipe = os.open(f"{INPUT}/js{number}", os.O_RDWR)

    def send(self, kind, number, value):
        os.write(self.pipe, struct.pack("IhBB", 0, value, kind, number))


def main():
    os.makedirs(INPUT)
    os.makedirs(f"{CONFIG}/pipewire/pipewire.conf.d")
    with open(f"{CONFIG}/pipewire/pipewire.conf.d/interface.conf", "w") as file:
        file.write("context.objects = [ { factory = adapter args = { factory.name = support.null-audio-sink "
                   "node.name = interface media.class = Audio/Source/Virtual audio.position = [ MONO ] } } ]\n")
    sound_file("plucks", lambda time: 0.3 * math.exp(-3 * (time % 1)))
    sound_file("hum", lambda time: 0.05)
    sound = start_sound()

    gamepad = Gamepad(0)
    gamepad.send(0x81, 0, 0)
    gamepad.send(0x82, 1, 100)
    bridge = Bridge()
    check("nothing is held while nobody plays", bridge.says(4) is None)
    gamepad.send(2, 1, 2500)
    check("a trembling stick isn't playing", bridge.says(2.5) is None)
    gamepad.send(1, 0, 1)
    check("a button is", bridge.says(3) == "held for A gamepad")
    pressed = time.monotonic()
    check("and it ends a while after", bridge.says(8) == "let go" and time.monotonic() - pressed > 2)
    other = Gamepad(1)
    other.send(0x81, 0, 0)
    time.sleep(1.5)
    other.send(1, 0, 1)
    check("one plugged in later counts too", bridge.says(3) == "held for A gamepad")
    subprocess.run(["wlrctl", "pointer", "move", "5", "5"], check=True)
    check("the mouse ends it at once", bridge.says(1) == "let go")
    gamepad.send(1, 0, 0)
    time.sleep(0.3)

    player = play("plucks")
    check("a guitar no program listens to is left alone", bridge.says(4) is None and not links("lux-bridge"))
    recorder = record()
    check("one that a program records is playing", bridge.says(8) == "held for An instrument")
    check("heard at the program's own port", "interface:" in links("lux-bridge"))
    stop(recorder)
    check("which it leaves together with the program", until(lambda: not links("lux-bridge"), 3))
    stop(player)

    touch_mouse(bridge)
    player, recorder = play("hum"), record()
    connected = until(lambda: "interface:" in links("lux-bridge"), 4)
    check("hum isn't playing", connected and bridge.says(6) is None)
    stop(player, recorder)

    stop(*sound)
    sound = start_sound()
    player, recorder = play("plucks"), record()
    check("it works again after PipeWire was restarted", bridge.says(9) == "held for An instrument")
    subprocess.run(["wlrctl", "pointer", "move", "5", "5"], check=True)
    check("and with the mouse it leaves PipeWire", until(lambda: "lux-bridge" not in output("pw-cli", "ls", "Node"), 0.9))
    check("lux-bridge ran all the time", bridge.process.poll() is None)


try:
    main()
finally:
    for process in reversed(running):
        process.terminate()
sys.exit(f"{len(failed)} failed" if failed else 0)
