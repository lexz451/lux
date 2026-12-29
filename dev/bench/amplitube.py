"""Starts AmpliTube's start command (session/lux-amplitube) again and again, with stand-ins for
Wine and PipeWire's tools: a second start has to bring up the open window, not a second one.

usage: dev/bench.sh --run python3 dev/bench/amplitube.py
"""

import os
import signal
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
from switcher import ipc, wait

APP = "amplitube 5.exe"
NOTHING = "#!/bin/sh\n"
STANDINS = {
    # What the script calls, by the first argument: the setup takes a second, a program is a window.
    "wine": '#!/bin/sh\ncase $1 in\nreg | regsvr32) ;;\n*) echo "$$" >> "$STARTED"\n'
            f'   exec foot --app-id="{APP}" sleep 1000 ;;\nesac\n',
    "wineboot": '#!/bin/sh\necho x >> "$SET_UP"\nsleep 1\n',
    # As when another of Wine's programs is still open: it goes on for a while.
    "wineserver": '#!/bin/sh\n[ ! -e "$STARTED" ] || sleep 3\n',
    "pw-metadata": NOTHING, "pw-link": NOTHING, "notify-send": NOTHING, "xdg-open": NOTHING,
}
failed = []


def windows(app=APP):
    return [view for view in ipc.call("window-rules/list-views") if view["app-id"] == app and view["mapped"]]


def check(what, true):
    print(f"{what}: {'ok' if true else 'FAILED'}", flush=True)
    if not true:
        failed.append(what)


def lines(path):
    return len(open(path).readlines()) if os.path.exists(path) else 0


with tempfile.TemporaryDirectory() as folder:
    for name, text in STANDINS.items():
        path = os.path.join(folder, "bin", name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as file:
            file.write(text)
        os.chmod(path, 0o755)
    program = os.path.join(folder, "wineprefixes/amplitube/drive_c/Program Files/IK Multimedia/AmpliTube 5/AmpliTube 5.exe")
    os.makedirs(os.path.dirname(program))
    open(program, "w").close()
    started = os.path.join(folder, "started")
    environment = dict(os.environ, PATH=os.path.join(folder, "bin") + ":" + os.environ["PATH"], XDG_DATA_HOME=folder,
                       STARTED=started, SET_UP=os.path.join(folder, "set-up"))
    running = []

    def start():
        # Without --inside it would ask the host's systemd.
        running.append(subprocess.Popen(["session/lux-amplitube", "--inside"], env=environment,
                                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
        return running[-1]

    def again(what):
        ended = start().wait(10)
        time.sleep(0.5)
        view = windows()
        check(what, ended == 0 and len(view) == 1 and view[0]["activated"] and not view[0]["minimized"])

    other = subprocess.Popen(["foot", "--app-id=other", "sleep", "1000"], stderr=subprocess.DEVNULL)
    try:
        wait("the other window", lambda: windows("other"))
        start(), start()
        wait("AmpliTube", windows, 15)
        time.sleep(1.5)
        check("started twice at once, the first time ever", len(windows()) == 1 and lines(started) == 1)
        check("prepared once", lines(environment["SET_UP"]) == 1)

        ipc.call("window-rules/focus-view", id=windows("other")[0]["id"])
        time.sleep(0.3)
        check("(behind another)", not windows()[0]["activated"])
        again("behind another")
        ipc.call("wm-actions/set-minimized", view_id=windows()[0]["id"], state=True)
        time.sleep(0.5)
        check("(minimized)", windows()[0]["minimized"])
        again("minimized")

        output = ipc.call("window-rules/list-outputs")[0]["id"]
        ipc.call("vswitch/set-workspace", x=1, y=0, **{"output-id": output})
        time.sleep(1)
        again("from another workspace")
        place = ipc.call("window-rules/output-info", id=output)["workspace"]
        check("back on its workspace", (place["x"], place["y"]) == (0, 0))

        for how in signal.SIGTERM, signal.SIGKILL:
            pid = int(open(started).readlines()[-1])
            os.kill(pid, how)
            wait("it to close", lambda: not windows())
            before = lines(started)
            time.sleep(0.3)
            start()  # Wine is still ending
            wait("AmpliTube again", windows)
            check(f"started after it ended ({how.name}), with Wine still there", lines(started) == before + 1)
    finally:
        other.kill()
        if os.path.exists(started):
            for pid in open(started):
                try:
                    os.kill(int(pid), signal.SIGKILL)
                except ProcessLookupError:
                    pass
        for process in running:
            process.wait(10)
print("amplitube: " + (f"{len(failed)} failed" if failed else "all fine"))
sys.exit(bool(failed))
