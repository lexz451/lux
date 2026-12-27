#!/usr/bin/python3
"""Google Drive in Files, against the pretend Google of fakedrive.py. run.sh starts it.

One function is one group of cases, named on the command line without its "t_". A line says "ok" or
"BAD"; "note" is a limit written down in apps/google-drive.md. After each case nothing may have been
deleted for good, and the backend must be the one that ran before.
"""
import hashlib, json, os, re, shutil, signal, subprocess, sys, threading, time, urllib.request

if not os.path.exists("/run/.containerenv") or os.path.exists("/run/.toolboxenv"):
    raise SystemExit("only inside a throwaway container")
import gi
gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib
sys.path.insert(0, os.path.dirname(__file__))
import fakedav

MOUNT = "google-drive://tester@example.com/"
URI = MOUNT + "My Drive"
GVFS = os.environ["XDG_RUNTIME_DIR"] + "/gvfs"
FUSE = GVFS + "/google-drive:host=example.com,user=tester/My Drive"
FOLDER, DOC = "application/vnd.google-apps.folder", "application/vnd.google-apps.document"
SHORTCUT = "application/vnd.google-apps.shortcut"
MB = 1 << 20
OUT = "/tmp/out"
KEPT = os.path.expanduser("~/Not saved on Google Drive")
COPIES = os.path.expanduser("~/.local/share/gvfs-google-drive/tester@example.com")
results = []


# --- The pretend Google --------------------------------------------------------------------------
def ctl(path, **obj):
    data = None if path in ("/state", "/log") else json.dumps(obj).encode()
    return json.loads(urllib.request.urlopen(urllib.request.Request("http://127.0.0.1:9999" + path, data)).read())


def put(name, fid, text=None, **more):
    return ctl("/put", name=name, id=fid, **({} if text is None else {"text": text}), **more)


def rule(match, times=1, **do):
    ctl("/rule", match=match, do=do, times=times)


def state(fid):
    return next((f for f in ctl("/state") if f["id"] == fid), None)


def named(name):
    return [f for f in ctl("/state") if f["name"] == name and not f["trashed"]]


def where(*ids):
    """For each file: "there", "trash" or "gone"."""
    now = {f["id"]: "trash" if f["trashed"] else "there" for f in ctl("/state")}
    return [now.get(i, "gone") for i in ids]


def content(fid):
    f = state(fid)
    return (f["revisions"][-1]["size"], f["revisions"][-1]["sha256"]) if f and f["revisions"] else None


def settle():
    """Who ends without closing a file isn't waited for: wait until the server had nothing to do for a moment."""
    before = None
    while True:
        log = [e for e in ctl("/log") if "what" in e]
        busy = any("status" not in e and "rule" not in e for e in log)
        if before == len(log) and not busy:
            return
        before = len(log)
        time.sleep(0.4)


def until(true, seconds=30):
    end = time.time() + seconds
    while not true() and time.time() < end:
        time.sleep(0.2)


def asked(what):
    return [e for e in ctl("/log") if re.search(what, e.get("what", ""))]


# --- This side -----------------------------------------------------------------------------------
def sha(data):
    data = data.encode() if isinstance(data, str) else data
    return (len(data), hashlib.sha256(data).hexdigest())


def filesha(path):
    return sha(open(path, "rb").read()) if os.path.exists(path) else None


def gfile(name):
    return Gio.File.new_for_uri(URI + "/" + GLib.uri_escape_string(name, "/", True))


def sh(cmd, timeout=60):
    """(exit code, what it said, seconds)"""
    t = time.time()
    try:
        r = subprocess.run(cmd, shell=isinstance(cmd, str), capture_output=True, text=True, errors="replace", timeout=timeout)
        out = r.returncode, "\n".join(l for l in (r.stdout + r.stderr).splitlines() if "UDisks2" not in l).strip()
    except subprocess.TimeoutExpired:
        out = "still waiting", ""
    return *out, round(time.time() - t, 1)


def attempt(call, *args):
    """The error's message, or None."""
    try:
        call(*args)
    except GLib.Error as e:
        return e.message


def save(name, data, etag=None):
    """What a text editor does."""
    return attempt(lambda: gfile(name).replace_contents(data.encode() if isinstance(data, str) else data, etag, False, 0, None))


def local(name, data):
    with open("/tmp/" + name, "wb") as f:
        f.write(data.encode() if isinstance(data, str) else data)
    return "/tmp/" + name


def names(folder=OUT):
    return sorted(os.path.relpath(os.path.join(d, f), folder) for d, _, fs in os.walk(folder) for f in fs)


def notifications():
    """A stand-in for lux-notifications: the list that what is told goes to."""
    if hasattr(notifications, "told"):
        return notifications.told
    told, bus = [], Gio.DBusConnection.new_for_address_sync(os.environ["DBUS_SESSION_BUS_ADDRESS"], Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)
    def heard(bus, message, incoming):
        if incoming and message.get_member() == "Notify":
            told.append(message.get_body().unpack()[3:5])
            answer = Gio.DBusMessage.new_method_reply(message); answer.set_body(GLib.Variant("(u)", (1,)))
            bus.send_message(answer, 0)
            return None
        return message
    bus.add_filter(heard)
    bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "RequestName", GLib.Variant("(su)", ("org.freedesktop.Notifications", 0)), None, 0, -1, None)
    notifications.bus, notifications.told = bus, told
    return told


def daemon():
    return sh("pgrep -x gvfsd-google")[1].split()


def start(lists=True):
    """Mount it anew, with nothing remembered, and look at the first folder as Files would."""
    sh(["gio", "mount", "-u", MOUNT], 10)
    sh("pkill -9 -x gvfsd-google; rm -rf %s; mkdir %s" % (OUT, OUT))
    for _ in range(20):
        sh(["gio", "mount", MOUNT])
        if sh(["gio", "info", MOUNT])[0] == 0:
            break
        time.sleep(0.3)
    else:
        raise RuntimeError("the drive can't be mounted")
    if lists:
        sh(["gio", "list", URI])
    start.daemon = daemon()
    ctl("/nolog")


def say(what, good, detail=""):
    results.append((what, good))
    print("%-4s %s%s" % ({True: "ok", False: "BAD", None: "note"}[good], what, "  | %s" % (detail,) if detail != "" else ""), flush=True)


def case(what, good, detail=""):
    """A case, and what holds for each: nothing deleted for good, the backend still running."""
    gone = [e["id"] for e in ctl("/log") if "deleted for good" in e]
    if gone:
        good, detail = False, "%s; DELETED FOR GOOD: %s" % (detail, gone)
    if daemon() != start.daemon:
        good, detail = False, "%s; THE BACKEND CRASHED" % (detail,)
        start(False)
    say(what, bool(good), "" if good and "-v" not in sys.argv else detail)


# --- The tests -----------------------------------------------------------------------------------
def t_build():
    """What is installed is built as Fedora builds its own, but for the build with checks for memory errors."""
    elf = {f: sh("readelf -hdlW --dyn-syms /usr/lib/" + f)[1] for f in ("lux-gvfs/libexec/gvfsd-fuse", "lux-gvfs/libexec/gvfsd-google", "lux-gvfs/lib/gvfs/libgvfsdaemon.so", "lux-gvfs/lib/gvfs/libgvfscommon.so", "lux-goa/libgoa-backend-1.0.so.2")}
    if not any("__asan" in e for e in elf.values()):
        for f, e in elf.items():
            missing = [w for w in ("DYN (", "BIND_NOW", "GNU_RELRO", "__stack_chk_fail") + ("_chk@",) * ("fuse" in f) if w not in e]
            say("%s is hardened" % f, not missing, missing or "")
    say("both licences are there", all(os.path.getsize("/usr/share/licenses/%s/COPYING" % n) > 20000 for n in ("lux-gvfs", "lux-goa")))


def t_basic():
    small, big = os.urandom(40000), os.urandom(20 * MB)
    local("small", small), local("big", big)
    ctl("/reset"); put("Sub", "1sub", mime=FOLDER); start()
    for name, data, how in (("small", small, "gio copy"), ("Sub/small", small, "gio copy"), ("big", big, "gio copy"), ("Sub/big", big, "gio copy"),
                            ("fsmall", small, "cp"), ("fbig", big, "cp"), ("Sub/fbig", big, "cp")):
        src = "/tmp/big" if data is big else "/tmp/small"
        r = sh(how.split() + [src, (FUSE if how == "cp" else URI) + "/" + name]); settle()
        f = [f for f in named(name.split("/")[-1]) if ("1sub" in f["parents"]) == name.startswith("Sub")]
        b = sh(how.split() + [(FUSE if how == "cp" else URI) + "/" + name, OUT + "/back"])
        case("%s %d kB up and down (%s)" % (how, len(data) // 1000, name), len(f) == 1 and content(f[0]["id"]) == sha(data) == filesha(OUT + "/back"), (r, b, f))
    fd = os.open(FUSE + "/fbig", os.O_RDONLY)
    good = all(os.pread(fd, 4096, off) == big[off:off + 4096] for off in (19 * MB, 5, 9 * MB, 20 * MB - 10))
    os.close(fd)
    case("reading here and there in a file", good)
    s = gfile("big").read(None)
    got = s.read_bytes(65536, None).get_data(); time.sleep(20)
    while b := s.read_bytes(1 << 18, None).get_data():
        got += b
    case("reading on after 20 s of silence", got == big, len(got))
    for n in ("50% off.txt", "100%41.txt", "naïve – 日本.txt", "a'b\"c\\d.txt", "end .txt ", "-dash", "#a?b&c=d.txt", ".hidden"):
        local("n", n)
        a, b = attempt(lambda: Gio.File.new_for_path("/tmp/n").copy(gfile(n), 0, None, None)), sh(["cp", "/tmp/n", FUSE + "/f" + n]); settle()
        case("the name %s" % n, all(len(f := named(x)) == 1 and content(f[0]["id"]) == sha(n) for x in (n, "f" + n)) and open(FUSE + "/" + n).read() == n, (a, b))
    case("a new folder", sh(["gio", "mkdir", URI + "/New"])[0] == 0 and sh(["mkdir", FUSE + "/New/In"])[0] == 0 and len(named("In")) == 1)
    e = sh(["gio", "rename", URI + "/small", "renamed"])
    case("rename", e[0] == 0 and len(named("renamed")) == 1 and "renamed" in sh(["gio", "list", URI])[1], e)
    ctl("/tokens", revoke=True)
    time.sleep(3); e = sh(["gio", "list", URI]), sh(["gio", "cat", URI + "/renamed"])
    case("the token ran out, as after a suspend: a new one is asked for", "renamed" in e[0][1] and e[1][0] == 0, e[0])
    bad = []
    for n in [2 ** k + d for k in range(9, 17) for d in (-1, 0, 1)]:
        ctl("/reset"); put("a.txt", "1a", "x"); start(False)
        body = json.dumps({"files": [{"id": "1a", "name": "a.txt", "mimeType": "text/plain", "size": "1", "parents": ["0A"]}]})
        rule("^GET /drive/v3/files\\?", body=body[:-1] + " " * (n - len(body)) + "}")
        bad += [n] * (sh(["gio", "list", URI])[1] != "a.txt")
    case("answers of 512 to 65537 bytes are read right", not bad, bad)


def t_save():
    ctl("/reset"); put("a.txt", "1a", "one\n"); start()
    for label, call, want in (
            ("replace, as an editor does", lambda: save("a.txt", "two\n"), "two\n"), ("an empty file", lambda: save("a.txt", ""), ""),
            ("> in a shell", lambda: sh("printf abc > '%s/a.txt'" % FUSE), "abc"),
            ("cp over it", lambda: sh(["cp", local("n", "copied"), FUSE + "/a.txt"]), "copied"), ("gio copy over it", lambda: sh(["gio", "copy", local("n", "gio"), URI + "/a.txt"]), "gio")):
        n = len(state("1a")["revisions"]); e = call(); settle()
        case("save, %s: the same Drive file with one version more" % label, content("1a") == sha(want) and len(state("1a")["revisions"]) == n + 1 and len(named("a.txt")) == 1, (e, content("1a")))
    r = sh("printf def >> '%s/a.txt'" % FUSE); settle()
    case("adding to a file with >> isn't possible, and says so", r[0] != 0 and content("1a") == sha("gio"), r)
    for label, call in (("sed -i", lambda: sh("sed -i s/gio/sed/ '%s/a.txt'" % FUSE)), ("a new file moved over it", lambda: sh("printf sed > '%s/.new' && sleep 1 && mv '%s/.new' '%s/a.txt'" % (FUSE, FUSE, FUSE)))):
        ctl("/reset"); put("a.txt", "1a", "gio"); start(); e = call(); settle()
        f = named("a.txt")
        case("save, %s: the old file with its versions is in Drive's trash" % label, len(f) == 1 and content(f[0]["id"]) == sha("sed") and (f[0]["id"] == "1a" or where("1a") == ["trash"]), (e, f, where("1a")))
    # Text Editor remembers the etag of what it read and of what it wrote.
    ctl("/reset"); put("a.txt", "1a", "start"); start()
    ok, data, tag = gfile("a.txt").load_contents(None)
    ok, tag2 = gfile("a.txt").replace_contents(b"here 1", tag, False, 0, None)
    case("saving twice in a row, each time only if nothing changed", save("a.txt", "here 2", tag2) is None and content("1a") == sha("here 2"), (tag, tag2))
    info = gfile("a.txt").query_info("etag::value", 0, None).get_etag()
    case("the mark of a version is the same however it is asked for", info and info == gfile("a.txt").load_contents(None)[2], info)
    ctl("/reset"); put("Letter", "1doc", mime=DOC); start()
    case("saving over a Google document is refused", save("Letter", "plain") and where("1doc") == ["there"] and len(ctl("/state")) == 1)
    ctl("/reset"); put("a.txt", "1a", "old", extra={"sharedWithMeTime": "2026-01-01T00:00:00.000Z", "capabilities": {"canEdit": False}}); start()
    rule("^PATCH /(upload/)?drive", status=403, reason="insufficientFilePermissions", domain="global")
    case("a file that may only be read: saving is refused", save("a.txt", "new") and content("1a") == sha("old"))


def moved(how, name):
    """Move a file or folder off the drive."""
    return sh(["mv", FUSE + "/" + name, OUT + "/"] if how == "mv" else ["gio", "move", URI + "/" + name, OUT + "/"], 120)


def t_moveoff():
    data = os.urandom(3 * MB); local("p", data)
    for how in ("gio move", "mv"):
        def fresh():
            ctl("/reset"); put("Dir", "1dir", mime=FOLDER); start()
            sh(["gio", "copy", "/tmp/p", URI + "/p"]); settle(); ctl("/nolog")
            return named("p")[0]["id"]
        i = fresh(); r = moved(how, "p"); settle()
        case("%s off the drive: whole here, the original in Drive's trash" % how, filesha(OUT + "/p") == sha(data) and where(i) == ["trash"], (r, where(i)))
        for label, do in (("breaks off", {"cut_after": MB}), ("comes too short, as if whole", {"short": MB}), ("comes with a wrong byte", {"spoil": True}),
                          ("answers 503 for long", {"status": 503})):
            i = fresh(); rule("alt=media", times=20, **do); r = moved(how, "p"); settle()
            # gvfs's folder asks again from where it broke off, so mv may get all of it.
            whole = r[0] == 0 and where(i) == ["trash"] and filesha(OUT + "/p") == sha(data)
            case("%s off the drive, the download %s: whole, or an error and the original stays" % (how, label), whole or (r[0] != 0 and where(i) == ["there"]), (r, where(i), filesha(OUT + "/p") == sha(data)))
        i = fresh(); rule("alt=media", rate=MB // 2)
        p = subprocess.Popen(["mv", FUSE + "/p", OUT] if how == "mv" else ["gio", "move", URI + "/p", OUT]); time.sleep(2); p.kill(); p.wait(); settle()
        case("%s off the drive, killed half way: the original stays" % how, where(i) == ["there"], where(i))
        for wait in (0, 3):
            i = fresh(); ctl("/edit", id=i, size=5 * MB, name="grown"); time.sleep(wait); r = moved(how, "p"); settle()
            case("%s off the drive, %d s after it grew on the web: whole here, or an error and still there" % (how, wait), where(i) == ["there"] or filesha(OUT + "/p") == content(i), (r, where(i)))
        i = fresh(); rule("^PATCH /drive", times=20, status=503); r = moved(how, "p")
        case("%s off the drive, the trash can't be reached: an error, and the original stays" % how, r[0] != 0 and where(i) == ["there"], r)
        # A folder. gio only moves files off.
        if how == "mv":
            ctl("/reset"); put("Dir", "1dir", mime=FOLDER); put("In", "1in", mime=FOLDER, parent="1dir")
            put("a", "1a", "a", parent="1dir"); put("b", "1b", "b", parent="1in"); start(); r = moved(how, "Dir"); settle()
            case("mv a folder off the drive: all here, the originals in the trash", names() == ["Dir/In/b", "Dir/a"] and where("1dir", "1in", "1a", "1b") == ["trash"] * 4, (r, names(), where("1dir", "1in", "1a", "1b")))
            ctl("/reset"); put("Dir", "1dir", mime=FOLDER); put("a", "1a", "a", parent="1dir"); put("p", "1b", size=MB, parent="1dir"); start()
            rule("alt=media.*|/1b\\?.*media", times=20, cut_after=1000); r = moved(how, "Dir"); settle()
            case("mv a folder off the drive, the downloads break off: the originals stay", r[0] != 0 and where("1dir", "1b") == ["there"] * 2, (r, names(), where("1dir", "1a", "1b")))
            for label, do in (("leaves a file out, and says that it isn't complete", {"without": "1b"}), ("has no files in it", {"body": "{}"})):
                ctl("/reset"); put("Dir", "1dir", mime=FOLDER); put("a", "1a", "a", parent="1dir"); put("b", "1b", "b", parent="1dir"); start()
                rule("^GET /drive/v3/files\\?.*1dir", times=20, **do); r = moved(how, "Dir"); settle()
                case("mv a folder off the drive, Google's list %s: an error, and all stays" % label, r[0] != 0 and where("1dir", "1b") == ["there"] * 2, (r, names(), where("1dir", "1a", "1b")))


def t_docs():
    def fresh():
        ctl("/reset"); put("Dir", "1dir", mime=FOLDER); put("Letter", "1doc", mime=DOC); put("Plan", "1plan", mime=DOC, parent="1dir"); put("a", "1a", "a", parent="1dir"); start()
    fresh(); r = sh(["gio", "copy", URI + "/Letter", OUT + "/Letter.docx"])
    case("a Google document is copied off as an exported file", r[0] == 0 and "exported" in open(OUT + "/Letter.docx").read(), r)
    fresh(); r = moved("gio move", "Letter")
    case("gio move of a Google document off the drive is refused, with the reason", r[0] != 0 and where("1doc") == ["there"] and "Google" in r[1], (r, where("1doc")))
    fresh(); r = moved("mv", "Letter")
    case("mv of a Google document off the drive is refused", r[0] != 0 and where("1doc") == ["there"], (r, where("1doc")))
    fresh(); r = moved("mv", "Dir"); settle()
    case("mv of a folder with a Google document in it: the document and the folder stay", r[0] != 0 and where("1dir", "1plan") == ["there"] * 2, (r, names(), where("1dir", "1plan", "1a")))
    fresh(); r = attempt(gfile("Letter").delete, None)
    case("deleting a Google document is refused, with the reason", r and "trash" in r and where("1doc") == ["there"], r)
    fresh(); ctl("/set", id="1doc", ownedByMe=False); start(); r = attempt(gfile("Letter").delete, None)
    case("  ... and someone else's, which can't go to the trash either: the message says where it can be done", r and "drive.google.com" in r and where("1doc") == ["there"], r)
    fresh(); r = attempt(gfile("Letter").trash, None)
    case("a Google document can be put in the trash", r is None and where("1doc") == ["trash"], r)
    fresh(); r = sh(["gio", "move", URI + "/Letter", URI + "/Dir/"])
    case("a Google document can be moved on the drive", r[0] == 0 and state("1doc")["parents"] == ["1dir"] and where("1doc") == ["there"], r)
    fresh(); r = sh(["gio", "copy", URI + "/Letter", URI + "/Copy"])
    case("a Google document can be copied on the drive, as a document", r[0] == 0 and [f["mimeType"] for f in named("Copy")] == [DOC], (r, named("Copy")))


def t_stale():
    for label, size in (("grew", 900000), ("shrank", 700)):
        for how in ("gio cat", "cat"):
            for wait in (0, 3):
                ctl("/reset"); put("a", "1a", size=50000); start(); sh(["cat", FUSE + "/a"])
                ctl("/edit", id="1a", size=size, name="new"); time.sleep(wait)
                # FUSE's own memory of the size lasts a second.
                time.sleep(1.1 if how == "cat" else 0)
                r = subprocess.run(["gio", "cat", URI + "/a"] if how == "gio cat" else ["cat", FUSE + "/a"], capture_output=True)
                case("a file %s on the web, read %d s later with %s: all of it, as it is now%s" % (label, wait, how, "" if wait else ", or an error"), sha(r.stdout) == content("1a") or (wait == 0 and r.returncode), (len(r.stdout), r.returncode, r.stderr[-200:]))
    ctl("/reset"); put("a", "1a", size=3 * MB); start()
    s = gfile("a").read(None); n = [len(s.read_bytes(65536, None).get_data())]; ctl("/edit", id="1a", size=2 * MB, name="new")
    def rest():
        while b := s.read_bytes(1 << 18, None).get_data():
            n[0] += len(b)
    e = attempt(rest)
    case("a file changed while it is being read: the old one whole, or an error", e or n[0] == 3 * MB, (e, n))
    # Saving.
    def opened():
        ctl("/reset"); put("a", "1a", "start"); start()
        return gfile("a").load_contents(None)[2]
    tag = opened(); ctl("/edit", id="1a", text="from the phone"); e = save("a", "from here", tag)
    case("changed on the web since it was opened: the save is stopped", e and content("1a") == sha("from the phone"), (tag, e))
    case("  ... and saving anyway works", save("a", "from here") is None and content("1a") == sha("from here") and len(state("1a")["revisions"]) == 3)
    tag = opened(); s = gfile("a").replace(tag, False, 0, None); s.write_all(b"from here", None); ctl("/edit", id="1a", text="from the phone"); e = attempt(s.close, None)
    case("changed on the web while it is being saved: the save is stopped", e and content("1a") == sha("from the phone"), e)
    tag = opened(); ctl("/set", id="1a", trashed=True); time.sleep(3); e = save("a", "from here", tag)
    case("put in the trash on the web, then saved here: an error, or a file outside the trash", e or [content(f["id"]) for f in named("a")] == [sha("from here")], (e, where("1a"), named("a")))
    tag = opened(); ctl("/set", id="1a", trashed=True); e = save("a", "from here")
    case("  ... the same at once, without a condition", e or [content(f["id"]) for f in named("a")] == [sha("from here")], (e, where("1a"), named("a")))
    ctl("/reset"); put("Dir", "1dir", mime=FOLDER); start(); sh(["gio", "list", URI + "/Dir"]); ctl("/set", id="1dir", trashed=True); e = save("Dir/new", "x")
    case("a new file in a folder that was put in the trash on the web: an error", e, (e, [(f["name"], f["trashed"]) for f in ctl("/state")]))
    ctl("/reset"); start(); put("a", "1a", "web"); time.sleep(3)
    case("a file made on the web shows after 3 s", "a" in sh(["gio", "list", URI])[1].split())
    ctl("/set", id="1a", name="b"); time.sleep(3)
    case("a file renamed on the web shows so after 3 s", sh(["gio", "list", URI])[1].split() == ["b"])


def writer(name, size, then):
    """A program that writes and then does something else than closing the file."""
    return subprocess.Popen([sys.executable, "-c", "import sys, time\nfrom gi.repository import Gio\n"
                             "s = Gio.File.new_for_uri(%r).replace(None, False, 0, None)\ns.write_all(b'n' * %d, None)\nprint(flush=True)\n%s" % (gfile(name).get_uri(), size, then)], stdout=subprocess.PIPE)


def t_killed():
    for name in ("old", "new", "Dir/new"):
        for size in (100000, 9 * MB):
            ctl("/reset"); put("old", "1a", "old text"); put("Dir", "1dir", mime=FOLDER); start()
            p = writer(name, size, "time.sleep(60)"); p.stdout.readline(); p.kill(); p.wait(); time.sleep(1); settle()
            case("a program killed while it saves %s (%d kB): no half file" % (name, size // 1000), content("1a") == sha("old text") and len(ctl("/state")) == 2, [(f["name"], f["revisions"]) for f in ctl("/state")])
            ctl("/reset"); put("old", "1a", "old text"); put("Dir", "1dir", mime=FOLDER); start()
            c, s = Gio.Cancellable(), gfile(name).replace(None, False, 0, None)
            s.write_all(b"n" * size, None); c.cancel(); e = attempt(s.close, c); time.sleep(1); settle()
            case("a program cancels its save of %s (%d kB): no half file" % (name, size // 1000), e and content("1a") == sha("old text") and len(ctl("/state")) == 2, (e, [(f["name"], f["revisions"]) for f in ctl("/state")]))
    ctl("/reset"); put("old", "1a", "old text"); start()
    local("big", os.urandom(20 * MB)); rule("^PUT /upload", rate=4 * MB)
    p = subprocess.Popen(["gio", "copy", "/tmp/big", URI + "/old"]); time.sleep(1.5); p.kill(); p.wait(); time.sleep(1); settle()
    case("gio copy killed in the middle: the old file stays", content("1a") == sha("old text"), state("1a"))
    p = writer("old", 5 * MB, "s.close(None); print('closed', flush=True)"); p.wait(); settle()
    case("a program that ends right after closing: saved", content("1a") == sha(b"n" * 5 * MB))
    ctl("/reset"); put("old", "1a", "old text"); start()
    p = subprocess.Popen(["sh", "-c", "(cat /tmp/big; sleep 60) > '%s/old'" % FUSE], start_new_session=True); time.sleep(3); os.killpg(p.pid, signal.SIGKILL); time.sleep(1); settle()
    say("a program killed while it writes through FUSE: gvfs can't tell that from a finished file", None, "versions now: %s" % [r["size"] for r in state("1a")["revisions"]])


def t_twins():
    def fresh(second="twin.txt", kind=None):
        ctl("/reset"); put("Dir", "1dir", mime=FOLDER)
        put("twin.txt", "1twinA", "twin A", parent="1dir")
        put(second, "1twinB", **({"mime": kind} if kind else {"text": "twin B"}), parent="1dir"); start()
    def listed():
        return [i.get_name() for i in gfile("Dir").enumerate_children("standard::*", 0, None)]
    fresh(); n = listed()
    case("two files of one name are both listed", len(set(n)) == 2, n)
    case("  ... and each opens as itself", sorted(gfile("Dir/" + x).load_contents(None)[1] for x in n) == [b"twin A", b"twin B"], n)
    shown = [i.get_display_name() for i in gfile("Dir").enumerate_children("standard::*", 0, None)]
    case("  ... with the names they have on the web", shown == ["twin.txt"] * 2, shown)
    r = sh(["cp", "-r", FUSE + "/Dir", OUT]); got = sorted(open(OUT + "/" + x).read() for x in names())
    case("  ... copying the folder brings both", got == ["twin A", "twin B"], (r, got))
    for how in ("mv", "Files"):
        fresh()
        if how == "mv":
            r = moved("mv", "Dir")
        else:
            # What Files does with a folder: each file by itself, then the folder.
            r = [sh(["gio", "move", gfile("Dir/" + x).get_uri(), OUT + "/" + x]) for x in listed()], attempt(gfile("Dir").delete, None)
        settle(); got = sorted(open(OUT + "/" + x).read() for x in names())
        case("  ... moving the folder off, as %s does: both here, both originals in the trash" % how, got == ["twin A", "twin B"] and where("1twinA", "1twinB", "1dir") == ["trash"] * 3, (r, names(), where("1twinA", "1twinB", "1dir")))
    fresh(); a, b = listed()
    save("Dir/" + b, "changed"); got = [content("1twinA"), content("1twinB")]
    case("  ... saving one changes only that one", got.count(sha("changed")) == 1 and len(ctl("/state")) == 3, got)
    e = attempt(gfile("Dir/" + a).delete, None); rest = gfile("Dir/" + b).query_exists(None)
    case("  ... deleting one leaves the other, under the name it had", e is None and sorted(where("1twinA", "1twinB")) == ["there", "trash"] and rest, (e, where("1twinA", "1twinB")))
    r = sh(["rm", "-r", FUSE + "/Dir"])
    case("  ... rm -r of the folder puts all in the trash", r[0] == 0 and where("1twinA", "1twinB", "1dir") == ["trash"] * 3, (r, where("1twinA", "1twinB", "1dir")))
    fresh(kind=FOLDER); put("in", "1in", "in", parent="1twinB"); start()
    r = moved("mv", "Dir"); settle()
    case("a file and a folder of one name, moved off: nothing is lost", len(names()) == 2 and where("1twinA", "1in") == ["trash"] * 2, (r, names(), where("1twinA", "1twinB", "1in")))
    fresh(kind=DOC); r = sh(["gio", "list", URI + "/Dir"])
    case("a file and a Google document of one name are both listed", len(r[1].split()) >= 2, r)
    fresh("other.txt"); r = sh(["gio", "rename", URI + "/Dir/other.txt", "twin.txt"])
    case("renaming to a name that is taken: refused, and nothing is lost", r[0] != 0 and where("1twinA", "1twinB") == ["there"] * 2 and len(set(listed())) == 2, (r, listed()))


def t_delete():
    """Everything that can delete or overwrite."""
    def fresh():
        ctl("/reset")
        for n in ("Photos", "Work"):
            put(n, "1" + n, mime=FOLDER)
        put("Photos", "1inner", mime=FOLDER, parent="1Work"); put("new", "1new", "new", parent="1inner")
        put("pic", "1pic", "pic", parent="1Photos"); put("x", "1x", "old x"); put("y", "1y", "new y"); put("Empty", "1empty", mime=FOLDER)
        start(); sh(["gio", "list", URI + "/Work"])
    everything = ["1Photos", "1Work", "1inner", "1new", "1pic", "1x", "1y", "1empty"]
    for label, call, trashed, fails in (
            ("gio remove", lambda: sh(["gio", "remove", URI + "/x"]), ["1x"], 0), ("rm", lambda: sh(["rm", FUSE + "/x"]), ["1x"], 0),
            ("gio trash", lambda: sh(["gio", "trash", URI + "/x"]), ["1x"], 0), ("rmdir of an empty folder", lambda: sh(["rmdir", FUSE + "/Empty"]), ["1empty"], 0),
            ("gio trash of a folder", lambda: sh(["gio", "trash", URI + "/Photos"]), ["1Photos", "1pic"], 0),
            ("rm -r", lambda: sh(["rm", "-r", FUSE + "/Work"]), ["1Work", "1inner", "1new"], 0),
            ("gio remove of a full folder", lambda: sh(["gio", "remove", URI + "/Photos"]), [], 1), ("rmdir of a full folder", lambda: sh(["rmdir", FUSE + "/Photos"]), [], 1),
            ("gio move over a file", lambda: sh(["gio", "move", URI + "/y", URI + "/x"]), ["1x"], 0), ("mv over a file", lambda: sh(["mv", FUSE + "/y", FUSE + "/x"]), ["1x"], 0),
            ("gio copy over a file on the drive", lambda: sh(["gio", "copy", URI + "/y", URI + "/x"]), ["1x"], 0),
            ("mv -T of a folder over a full one", lambda: sh(["mv", "-T", FUSE + "/Work/Photos", FUSE + "/Photos"]), [], 1),
            ("mv of a folder to where one of its name is", lambda: sh(["mv", FUSE + "/Work/Photos", FUSE + "/"]), [], 1),
            ("mv -T of a file over a folder", lambda: sh(["mv", "-T", FUSE + "/x", FUSE + "/Empty"]), [], 1),
            ("deleting the drive itself", lambda: sh(["gio", "remove", URI]), [], 1), ("putting the drive itself in the trash", lambda: sh(["gio", "trash", URI]), [], 1),
            ("moving a folder into itself", lambda: sh(["gio", "move", URI + "/Work", URI + "/Work/Photos/Work"]), [], 1)):
        fresh(); r = call(); settle(); w = dict(zip(everything, where(*everything)))
        case("%s: %s" % (label, "refused" if fails else "in the trash"), bool(r[0]) == bool(fails) and w == {k: "trash" if k in trashed else "there" for k in everything}, (r, {k: v for k, v in w.items() if v != "there"}))
    flags = Gio.FileCopyFlags.OVERWRITE | Gio.FileCopyFlags.NOFOLLOW_SYMLINKS | Gio.FileCopyFlags.NO_FALLBACK_FOR_MOVE
    fresh()
    try:
        gfile("Work/Photos").move(gfile("Photos"), flags, None, None); e = None
    except GLib.Error as x:
        e = x
    case("Merge in Files: the folder there stays, and Files goes on file by file", e and e.matches(Gio.io_error_quark(), Gio.IOErrorEnum.WOULD_MERGE) and where(*everything) == ["there"] * 8, e)
    # Files offers to merge, or to replace a file, only if it is told so. It deletes what is in the way otherwise.
    os.makedirs("/tmp/tree/Photos", exist_ok=True); local("tree/Photos/pic", "here")
    for label, source in (("a folder on the drive", gfile("Work/Photos")), ("a folder from here", Gio.File.new_for_path("/tmp/tree/Photos"))):
        for to, over, want in (("Photos", False, "EXISTS"), ("Photos", True, "WOULD_MERGE"), ("Work/Photos", True, "WOULD_MERGE"), ("Photos2", False, "WOULD_RECURSE"), ("x", False, "EXISTS"), ("x", True, "WOULD_RECURSE")):
            if to == "Work/Photos" and "drive" in label:
                continue
            fresh(); e = None
            try:
                source.copy(gfile(to), Gio.FileCopyFlags.OVERWRITE if over else 0, None, None, None)
            except GLib.Error as x:
                e = x
            case("copying %s to %s%s: Files hears %s" % (label, to, ", over what is there" if over else "", want), e and e.matches(Gio.io_error_quark(), getattr(Gio.IOErrorEnum, want)) and where(*everything) == ["there"] * 8, e)
    # Only who owns a file can put it in the trash. A move or copy over it fails then, and changes nothing.
    other = {"ownedByMe": False, "owners": [{"displayName": "Else", "emailAddress": "else@example.com"}]}
    for label, more, faults in (("a file of someone else", other, 0), ("a file in a shared drive that may not be trashed", {"ownedByMe": False, "driveId": "0ADrive", "capabilities": {"canTrash": False}}, 0),
                                ("a file, and the trash can't be reached", {}, 20)):
        for how in ("gio move", "mv", "gio copy"):
            for to, over in (("x", "1x"), ("Photos/y", "1pic")):
                fresh(); ctl("/set", id=over, name=to.split("/")[-1], **more); start()
                if faults:
                    rule("^PATCH /drive/v3/files/%s" % over, times=faults, status=503)
                root = state("1y")["parents"]; r = sh(["mv", FUSE + "/y", FUSE + "/" + to] if how == "mv" else how.split() + [URI + "/y", URI + "/" + to], 120); settle()
                y = state("1y"); left = [f["id"] for f in named(to.split("/")[-1]) if f["parents"] == state(over)["parents"]]
                case("%s over %s (%s): an error, and all is as it was" % (how, label, to), r[0] != 0 and (y["name"], y["parents"]) == ("y", root) and where("1y", over) == ["there"] * 2 and left == [over]
                     and "y" in sh(["gio", "list", URI])[1].split(), (r, y, left))
    fresh(); ctl("/set", id="1x", **other); start(); ctl("/rule", match="^PATCH /drive/v3/files/1y", do={"status": 503}, times=20, skip=1); r = sh(["gio", "move", URI + "/y", URI + "/x"], 120)
    case("  ... and if it can't be moved back: the message says that it was moved", r[0] != 0 and "was moved" in r[1] and where("1x", "1y") == ["there"] * 2 and state("1y")["name"] == "x", (r, state("1y")))
    # The list still names a file that was just deleted, and not yet one that was just made.
    fresh(); time.sleep(5); ctl("/lag", seconds=5); e = attempt(gfile("Photos/pic").delete, None), attempt(gfile("Photos").delete, None)
    case("a folder emptied and removed while Google's lists lag", e == (None, None) and where("1Photos", "1pic") == ["trash"] * 2, e)
    fresh(); time.sleep(5); ctl("/lag", seconds=5); e = save("Empty/new", "x"), attempt(gfile("Empty").delete, None)
    case("a folder just filled isn't empty, though Google's lists lag", e[0] is None and e[1] and where("1empty") == ["there"], e)
    case("  ... and lists what was just made", sh(["gio", "list", URI + "/Empty"])[1] == "new" and open(FUSE + "/Empty/new").read() == "x")
    # Shortcuts, what others own, shared drives.
    fresh(); put("To Photos", "1short", mime=SHORTCUT, extra={"shortcutDetails": {"targetId": "1Photos", "targetMimeType": FOLDER}}); start()
    r = sh(["rm", "-r", FUSE + "/To Photos"]); settle()
    case("rm -r of a shortcut to a folder: what is in the folder stays", where("1Photos", "1pic") == ["there"] * 2, (r, where("1short", "1Photos", "1pic")))
    r = sh(["gio", "trash", URI + "/To Photos"])
    case("a shortcut can be put in the trash, by itself", r[0] == 0 and where("1short", "1Photos", "1pic") == ["trash", "there", "there"], (r, where("1short", "1Photos", "1pic")))
    fresh(); ctl("/set", id="1x", ownedByMe=False, owners=[{"displayName": "Else", "emailAddress": "else@example.com"}]); start()
    e = attempt(gfile("x").delete, None)
    case("deleting a file of someone else: it is only taken out of the folder", where("1x") == ["there"], (e, state("1x")))


def t_upload():
    """A failed upload is told as one, and the old file stays."""
    new = os.urandom(3 * MB); local("n", new)
    for name in ("a", "Dir/new"):
        for label, m, do in (("503 at the end", "^PUT /upload", {"status": 503}), ("503 before reading", "^PUT /upload", {"early": 503}), ("the connection breaks", "^PUT /upload", {"cut_after": MB}),
                             ("the answer gets lost", "^PUT /upload", {"lost": True}), ("Google keeps half of it", "^PUT /upload", {"short": MB}), ("Google keeps other bytes", "^PUT /upload", {"spoil": True}),
                             ("429 at the start", "^(PATCH|POST) /upload", {"status": 429, "reason": "rateLimitExceeded"}), ("503 at the start for long", "^(PATCH|POST) /upload", {"status": 503, "times": 20}),
                             ("quota is full", "^(PATCH|POST) /upload", {"status": 403, "reason": "storageQuotaExceeded"})):
            ctl("/reset"); put("a", "1a", "old"); put("Dir", "1dir", mime=FOLDER); start(); times = do.get("times", 1)
            rule(m, times=times, **{k: v for k, v in do.items() if k != "times"}); e = save(name, new)
            there = content("1a") if name == "a" else content(named("new")[0]["id"]) if named("new") else None
            case("save %s, %s: whole, or an error" % (name, label), e or there == sha(new), (e, there))
            case("  ... the old file is still there or in its versions", (where("1a") == ["there"]) and state("1a")["revisions"][0]["size"] == 3)
            ctl("/norules"); e = save(name, new)
            case("  ... saving again works", e is None and sha(new) == content(named(name.split("/")[-1])[0]["id"]) and len(named(name.split("/")[-1])) == 1, (e, named(name.split("/")[-1])))
    ctl("/reset"); start(); big = os.urandom(20 * MB + 5); rule("^PUT /upload", times=2, keep=5 * MB); e = save("a", big)
    case("Google takes only a part of a piece: the rest is sent again", e is None and content(named("a")[0]["id"]) == sha(big), (e, len(asked("^PUT"))))
    ctl("/reset"); start(); big = big[:16 * MB]; e = save("a", big)
    case("a file of exactly two pieces", e is None and content(named("a")[0]["id"]) == sha(big), (e, len(asked("^PUT"))))
    for label, m, do in (("503 at the end", "^PUT /upload", {"status": 503}), ("the connection breaks", "^PUT /upload", {"cut_after": MB}), ("Google keeps half of it", "^PUT /upload", {"short": MB}), ("503 at the start", "^POST /upload", {"early": 503}), ("503 for a small file", "^(POST|PUT) /upload", {"status": 503})):
        for name in ("p", "Dir/p"):
            ctl("/reset"); put("Dir", "1dir", mime=FOLDER); start(); data = new if "small" not in label else b"the only copy"; local("p", data)
            rule(m, times=20, **do); r = sh(["gio", "move", "/tmp/p", URI + "/" + name])
            case("gio move onto the drive (%s), %s: the file here stays" % (name, label), r[0] != 0 and filesha("/tmp/p") == sha(data), (r, named("p")))
    for name in ("p", "Dir/p"):
        def fresh(data):
            ctl("/reset"); put("Dir", "1dir", mime=FOLDER); start(); local("p", data)
        for label, do in (("keeps other bytes", {"spoil": True}), ("keeps half of it", {"short": MB})):
            fresh(new); rule("^PUT /upload", times=20, **do); r = sh(["gio", "copy", "/tmp/p", URI + "/" + name])
            case("gio copy onto the drive (%s), Google %s: an error" % (name, label), r[0] != 0, r)
        for how in ("move", "copy"):
            fresh(new); rule("^PUT /upload", rate=MB); p = subprocess.Popen(["gio", how, "/tmp/p", URI + "/" + name], stderr=subprocess.DEVNULL); time.sleep(1.5)
            with open("/tmp/p", "ab") as f:
                f.write(b"the end of the recording")
            r = p.wait(); settle(); there = content(named("p")[0]["id"]) if named("p") else None; whole = sha(new + b"the end of the recording")
            if how == "move":
                case("gio move onto the drive (%s) of a file that is still being written: whole there, or an error and it stays here" % name, r == 0 and there == whole or r != 0 and filesha("/tmp/p") == whole, (r, there, filesha("/tmp/p")))
            else:
                case("gio copy of the same: as it was at the start, or whole", r == 0 and there in (sha(new), whole), (r, there))
            fresh(b""); r = sh(["gio", how, "/tmp/p", URI + "/" + name]); settle()
            case("gio %s of an empty file onto the drive (%s)" % (how, name), r[0] == 0 and content(named("p")[0]["id"]) == sha("") and os.path.exists("/tmp/p") == (how == "copy"), r)
    ctl("/reset"); start(); local("p", new); r = sh(["gio", "move", "/tmp/p", URI + "/"]); settle()
    case("gio move onto the drive: there, and gone here", r[0] == 0 and not os.path.exists("/tmp/p") and content(named("p")[0]["id"]) == sha(new), r)
    # Who writes through FUSE is told in close(), and a copy stays for those who don't look.
    shutil.rmtree(KEPT, ignore_errors=True); told = notifications(); told.clear(); kept = []
    def failed(name, command, want, says):
        ctl("/reset"); start(); local("p", new); rule("^PUT /upload", times=20, cut_after=1); r = sh(command); kept.append(name); until(lambda: len(told) == len(kept))
        return bool(r[0]) == says and filesha("/tmp/p") == sha(new) and filesha(KEPT + "/" + name) == sha(want) and len(told) == len(kept) and not named(name.split()[-1]), (r, told[-1:], os.path.exists("/tmp/p"), names(KEPT) if os.path.exists(KEPT) else None)
    case("mv onto the drive through FUSE, the upload fails: mv says so and keeps its file", *failed("p", ["mv", "/tmp/p", FUSE + "/"], new, True))
    case("a second time: a copy is kept beside the first, and told about", *failed("2 p", ["mv", "/tmp/p", FUSE + "/"], new, True))
    case("the shell itself doesn't look: a copy is kept and told about", *failed("e", "echo text > '%s/e'" % FUSE, "text\n", False))
    case("a program ends without closing: a copy is kept and told about", *failed("w", ["python3", "-c", "import os, sys; os.write(os.open(sys.argv[1], os.O_WRONLY | os.O_CREAT), b'text'); os._exit(0)", FUSE + "/w"], "text", False))
    ctl("/reset"); start(); local("p", new); rule("^PUT /upload", rate=MB // 2); p = subprocess.Popen(["mv", "/tmp/p", FUSE + "/"], stderr=subprocess.DEVNULL); time.sleep(1.5); sh("pkill -9 -x gvfsd-google"); r = p.wait(); start()
    case("mv onto the drive through FUSE, the backend is killed: mv says so, and a copy is kept at the next start", r != 0 and filesha("/tmp/p") == sha(new) == filesha(KEPT + "/3 p"), (r, names(KEPT)))
    ctl("/reset"); start(); local("p", new); r = sh(["mv", "/tmp/p", FUSE + "/"]); settle()
    case("mv onto the drive through FUSE: no copy is left when it worked", content(named("p")[0]["id"]) == sha(new) and not names(os.path.expanduser("~/.local/share/gvfs-google-drive")), r)
    kept = names(KEPT)
    ctl("/reset"); start(); local("p", new); rule("^POST /upload", times=20, status=503); r = sh(["mv", "/tmp/p", FUSE + "/"]); settle()
    case("mv onto the drive through FUSE, the upload can't start: mv says so and keeps its file", r[0] != 0 and filesha("/tmp/p") == sha(new) and names(KEPT) == kept, r)


def t_names():
    """The longest names there are, also for the copy that is kept of what could not be saved."""
    shutil.rmtree(KEPT, ignore_errors=True); told = notifications()
    for name in ("n" * 248, "n" * 249, "n" * 255, "日" * 85, "XXXXXX a XXXXXX"):
        ctl("/reset"); start(); r = sh(["cp", local("n", name), FUSE + "/" + name]); settle(); f = named(name)
        case("cp to a name of %d bytes (%s...)" % (len(name.encode()), name[:8]), r[0] == 0 and len(f) == 1 and content(f[0]["id"]) == sha(name), r)
    for name, again in (("n" * 251 + ".txt", "2 " + "n" * 236 + ".txt"), ("日" * 85, "2 " + "日" * 80), ("XXXXXX a XXXXXX", "2 XXXXXX a XXXXXX")):
        for want in (name, again):
            ctl("/reset"); start(); before = len(told); rule("^PUT /upload", times=20, cut_after=1); r = sh(["cp", local("n", name), FUSE + "/" + name]); until(lambda: len(told) > before)
            case("  ... the upload fails: the copy is kept as %s..." % want[:16], r[0] != 0 and filesha(KEPT + "/" + want) == sha(name) and len(told) == before + 1 and not os.listdir(COPIES), (r, os.listdir(COPIES), [n[:20] for n in names(KEPT)], before, told[before:]))


class Place:
    """A folder of gvfs's FUSE folder, and what the server behind it has."""
    def __init__(self, name):
        self.name = name
        self.share = "smb"

    @property
    def dir(self):
        return {"Drive": FUSE, "WebDAV": GVFS + "/dav:host=localhost,port=8080,ssl=false", "SMB": GVFS + "/smb-share:server=localhost,share=" + self.share}[self.name]

    def mount(self):
        # Again each time: Fedora's WebDAV backend (gvfs 1.62.0) crashes when the connection breaks while it sends.
        def there():
            sh(["gio", "mount", "-a", {"WebDAV": "dav://localhost:8080/", "SMB": "smb://localhost/" + self.share}[self.name]])
            return os.path.isdir(self.dir)
        if self.name != "Drive":
            until(there)

    def fresh(self, **files):
        """Only these files."""
        if self.name == "Drive":
            ctl("/reset")
            for n, text in files.items():
                put(n, "1" + n, text)
            start()
        elif self.name == "WebDAV":
            fakedav.fault["now"] = None; fakedav.files.clear(); fakedav.files.update({n: t.encode() for n, t in files.items()})
        else:
            sh("chmod -R u+rwX /var/smb; rm -rf /var/smb/* /var/smb/.[a-z]*")
            for n, t in files.items():
                open("/var/smb/" + n, "w").write(t)
        # FUSE's memory of what was there lasts a second.
        time.sleep(1.1); self.share = "smb"; self.mount(); os.listdir(self.dir)

    def fail(self, when, size, old):
        if self.name == "Drive":
            full = {"status": 403, "reason": "storageQuotaExceeded"}
            rule({"start": "^(POST|PATCH) /upload"}.get(when, "^PUT /upload"), times=99, **({"cut_after": size // 2} if when == "middle" else full))
        elif self.name == "WebDAV":
            fakedav.fault["now"] = when
        elif when == "start":
            os.chmod("/var/smb/" + old, 0o444); os.chmod("/var/smb", 0o555)
        elif when == "middle":
            open("/var/smb/.full", "wb").write(b"x" * (30 * MB - size // 2))
        else:
            open("/var/sticky/" + old, "w").write("old text"); self.share = "sticky"; self.mount()

    def has(self, name):
        if self.name == "Drive":
            f = named(name)
            return content(f[0]["id"]) if len(f) == 1 else None
        if self.name == "WebDAV":
            return sha(fakedav.files[name]) if name in fakedav.files else None
        return filesha("/var/%s/%s" % (self.share, name))


PIECES = """import os, sys
f = open(sys.argv[1], "wb"); data = open("/tmp/p", "rb").read()
for i in range(0, len(data), 1 << 20): f.write(data[i:i + (1 << 20)])
%sf.close()"""
# What writes /tmp/p to "%s". The last number: does the program tell when it could not be saved?
PROGRAMS = {
    "cp": ("cp /tmp/p '%s'", 1), "mv": ("mv /tmp/p '%s'", 1), "cat >": ("cat /tmp/p > '%s'", 1),
    "three programs in one >": ("{ head -c 1000000; head -c 1000000; cat; } < /tmp/p > '%s'", 0),
    "echo > (the shell itself)": ("echo \"$(cat /tmp/text)\" > '%s'", 0),
    "rsync": ("rsync /tmp/p '%s'", 1),
    "dd": ("dd if=/tmp/p of='%s' bs=1M", 1), "dd conv=fsync": ("dd if=/tmp/p of='%s' bs=1M conv=fsync", 1),
    "python, in pieces": ("python3 -c '" + PIECES % "" + "' '%s'", 1),
    "python that truncates what it just opened": ("python3 -c '" + PIECES.replace("data = open", "f.truncate(0); data = open") % "" + "' '%s'", 1), "python with fsync": ("python3 -c '" + PIECES % "f.flush(); os.fsync(f.fileno()); " + "' '%s'", 1)}


def t_fuse():
    """What a program without gvfs is told when its file could not be saved."""
    fakedav.start()
    data = os.urandom(5 * MB); text = "text\n" * 4000
    for where_ in os.environ.get("PLACES", "Drive WebDAV SMB").split():
        place = Place(where_)
        for how, (command, tells) in PROGRAMS.items():
            want = sha(text) if "echo" in how else sha(data)
            wrong = []
            for when in (None, "start", "middle", "end"):
                for name in ("old", "new"):
                    if where_ == "SMB" and when == "end" and name == "new":
                        continue
                    local("p", data); local("text", text.rstrip("\n")); place.fresh(old="old text")
                    if when:
                        place.fail(when, want[0], "old")
                    r = sh(command % (place.dir + "/" + name)); settle() if where_ == "Drive" else time.sleep(0.2)
                    has, gone = place.has(name), not os.path.exists("/tmp/p")
                    # rsync wants to set permissions, which these places don't have, and complains when all is saved.
                    fine = r[0] == 0 or "failed to set permissions" in r[1] and "failed to set permissions" not in r[1].splitlines()[-1]
                    good = fine and has == want if when is None else has != want and not gone and (r[0] != 0 or not tells)
                    if where_ == "Drive" and when:
                        # mv takes away what is in its way first: it is in the trash then.
                        good = good and (has is None if name == "new" else has == sha("old text") or how == "mv" and where("1old") == ["trash"])
                    wrong += [] if good else [(name, when, r, has)]
            what = "%s: %s, whole or not at all, and " % (where_, how) + ("the program says so" if tells else "the shell doesn't look")
            (case if where_ == "Drive" else say)(what, not wrong, wrong or "")


def t_descriptors():
    """A file is saved at the last close(), not at the first one, and errors reach whoever can still hear them."""
    data = os.urandom(3 * MB); more = os.urandom(MB)
    fakedav.start()
    for where_ in os.environ.get("PLACES", "Drive WebDAV SMB").split():
        place = Place(where_); adds = where_ == "SMB"
        def after(name):
            settle() if where_ == "Drive" else time.sleep(0.3)
            return place.has(name)
        def check(what, good, detail):
            (case if where_ == "Drive" else say)("%s: %s" % (where_, what), bool(good), detail)
        def run(code):
            """Python code with the file's name in f, and p() to write what is in /tmp/p, /tmp/more or a text."""
            return sh(["python3", "-c", "import os, subprocess, sys, time\nf = %r\nT = os.O_CREAT | os.O_TRUNC\ndef p(fd, x):\n    x = open(x, 'rb').read()\n    while x: x = x[os.write(fd, x):]\n%s" % (place.dir + "/f", code)])
        local("p", data); local("more", more)
        place.fresh(f="old text"); r = run("a = os.open(f, os.O_WRONLY | T); b = os.dup(a); os.close(a); p(b, '/tmp/p'); c = os.dup(b); os.close(b); p(c, '/tmp/more'); os.close(c)")
        check("copies of a descriptor, closed one by one while it is written", r[0] == 0 and after("f") == sha(data + more), (r, place.has("f")))
        place.fresh(f="old text"); r = run("a = os.open(f, os.O_WRONLY | T); c = subprocess.Popen('sleep 1; cat /tmp/p; sleep 1; cat /tmp/more', shell=True, stdout=a); os.close(a); sys.exit(c.wait())")
        check("a child goes on writing after its parent closed the file", r[0] == 0 and after("f") == sha(data + more), (r, place.has("f")))
        place.fresh(f="old text"); sh("(sleep 2; cat /tmp/p) > '%s/f' 2> /dev/null &" % place.dir); time.sleep(3.5)
        check("a child goes on writing after its parent ended", after("f") == sha(data), place.has("f"))
        place.fresh(f="old text"); r = sh("exec 3> '%s/f'; cat /tmp/p >&3; cat /tmp/more >&3; exec 3>&-" % place.dir)
        check("exec 3> in a script", r[0] == 0 and after("f") == sha(data + more), (r, place.has("f")))
        place.fresh(f="old text"); r = run("r = os.open(f, os.O_RDONLY); os.read(r, 3); a = os.open(f, os.O_WRONLY | T); p(a, '/tmp/p'); os.close(r); p(a, '/tmp/more'); os.close(a)")
        check("the program had it open for reading too", r[0] == 0 and after("f") == sha(data + more), (r, place.has("f")))
        place.fresh(f="old text"); r = run("a = os.open(f, os.O_WRONLY | T); p(a, '/tmp/p'); r = subprocess.run(['cat', f], stdout=subprocess.DEVNULL).returncode\ntry: p(a, '/tmp/more'); os.close(a); print('saved')\nexcept OSError as e: print(e)")
        good = after("f") == sha(data + more) if where_ != "WebDAV" else "saved" not in r[1]
        check("another program reads it meanwhile: " + ("all is there" if where_ != "WebDAV" else "the writer gets an error"), good, (r, place.has("f")))
        place.fresh(f="old text"); r = run("a = os.open(f, os.O_WRONLY | T); p(a, '/tmp/p'); os.fsync(a); now = 1\ntry: p(a, '/tmp/more'); os.close(a); print('saved')\nexcept OSError as e: print(e)")
        check("writing on after fsync: " + ("works" if adds else "an error, with what was there at the fsync"), after("f") == (sha(data + more) if adds else sha(data)) and ("saved" in r[1]) == adds, (r, place.has("f")))
        for label, opened in (("O_WRONLY", "os.O_WRONLY | T"), ("O_RDWR", "os.O_RDWR | T")):
            place.fresh(f="old text"); r = run("a = os.open(f, %s); os.ftruncate(a, 0); p(a, '/tmp/p'); os.close(a)" % opened)
            check("a file opened with %s and truncated again: saved, with no empty version" % label, r[0] == 0 and after("f") == sha(data) and (where_ != "Drive" or len(state("1f")["revisions"]) == 2), (r, place.has("f")))
        place.fresh(f="old text"); r = run("a = os.open(f, os.O_WRONLY | T); p(a, '/tmp/more'); os.lseek(a, 0, 0); os.ftruncate(a, 0); p(a, '/tmp/p'); os.close(a)")
        check("a program that empties what it wrote and starts over: " + ("saved" if where_ != "Drive" else "it can't go back, and hears so"), (r[0] == 0 and after("f") == sha(data)) if where_ != "Drive" else "Illegal seek" in r[1], (r, place.has("f")))
        place.fresh(f="old text"); r = run("a = os.open(f, os.O_WRONLY | T); p(a, '/tmp/more'); os.ftruncate(a, 0); os.close(a)")
        check("a program that empties what it wrote: an empty file", r[0] == 0 and after("f") == sha(""), (r, place.has("f")))
        place.fresh(f="old text"); r = sh("cat /tmp/more >> '%s/f'" % place.dir)
        check(">>" + ("" if adds else " isn't possible, and says so"), after("f") == sha(b"old text" + more) if adds else r[0] != 0 and after("f") == sha("old text"), (r, place.has("f")))
        place.fresh(f="old text"); r = sh("sed -i s/old/new/ '%s/f'" % place.dir)
        check("sed -i", r[0] == 0 and after("f") == sha("new text"), (r, place.has("f")))
        for when in ("start", "middle", "end"):
            place.fresh(f="old text")
            if where_ == "SMB" and when != "start":
                continue
            place.fail(when, 8, "f"); r = sh("sed -i s/old/new/ '%s/f'" % place.dir)
            check("sed -i, refused at the %s: it says so" % when, r[0] != 0 and after("f") == sha("old text"), (r, place.has("f")))
        for name in ("f", "new"):
            place.fresh(f="old text"); r = sh(": > '%s/%s'" % (place.dir, name))
            check(": > %s: an empty file" % name, r[0] == 0 and after(name) == sha(""), (r, place.has(name)))
        for i in range(60):
            os.makedirs("/tmp/many", exist_ok=True); local("many/%d" % i, "file %d" % i)
        place.fresh(); r = sh("cp /tmp/many/* '%s/'" % place.dir, 120)
        check("cp of 60 small files", r[0] == 0 and all(after(str(i)) == sha("file %d" % i) for i in (0, 31, 59)), r)
        print("     ", r[2], "s")


def t_crowd():
    """Many programs look at, read, write and replace one file at once: the folder must live on. SMB, for its speed."""
    from concurrent.futures import ThreadPoolExecutor
    place = Place("SMB"); place.fresh(f="old text"); f = place.dir + "/f"; pid = sh("pgrep -x gvfsd-fuse")[1]
    texts = ["old text"] + [str(k) * 5000 for k in range(1, 4)]; other = []; done = []; end = time.time() + 20
    def look(k):
        os.stat(f)
    def read(k):
        other.extend([t[:20] for t in [open(f).read()] if t and t not in texts])
    def write(k):
        open(f, "w").write(texts[1])
    def replace(k):
        with open("%s%d" % (f, k), "w") as w:
            w.write(texts[k]); w.flush()
            if k == 3:  # before it is closed
                os.rename("%s%d" % (f, k), f)
        if k != 3:
            os.rename("%s%d" % (f, k), f)
    def again(what, k):
        n = 0
        while time.time() < end:
            try:
                what(k); n += 1
            except OSError as e:  # gone for a moment, or busy
                if e.errno in (103, 107):
                    break
        done.append((what.__name__, n))
    with ThreadPoolExecutor(12) as x:
        [x.submit(again, *w) for w in [(look, 0)] * 4 + [(read, 0)] * 4 + [(write, 0), (replace, 2), (replace, 3)]]
    say("a crowd at one file: the folder is still there", os.path.isdir(place.dir) and pid == sh("pgrep -x gvfsd-fuse")[1], done)
    say("a crowd at one file: nobody read what nobody wrote", not other, other[:5])


def t_right():
    """An account that was added before the sign-in asked for Drive."""
    ctl("/reset"); start(); sh(["gio", "mount", "-u", MOUNT], 10)
    rule("^GET /drive/v3/drives", times=99, status=403, reason="insufficientPermissions", domain="global", message="Request had insufficient authentication scopes."); r = sh(["gio", "mount", MOUNT])
    say("an account without the right to Drive: the message says to sign in again", r[0] != 0 and "Sign in again" in r[1], r)
    ctl("/reset"); start()


def t_hang():
    """One request without an answer."""
    def fresh():
        ctl("/reset"); put("Sub", "1sub", mime=FOLDER); put("Other", "1other", mime=FOLDER); put("in", "1in", "in", parent="1other"); put("a", "1a", "a"); put("b", "1b", "b"); put("big", "1big", size=3 * MB); start()
    def others():
        """Seconds for what else one does, or what fails."""
        t = time.time()
        for cmd in (["gio", "info", URI + "/a"], ["stat", FUSE + "/a"], ["gio", "list", URI + "/Other"], ["gio", "cat", URI + "/Other/in"], ["cat", FUSE + "/b"], ["cp", local("n", "n"), FUSE + "/Other/n"], ["gio", "copy", "/tmp/n", URI + "/Other/m"]):
            r = sh(cmd, 8)
            if r[0] != 0:
                return " ".join(cmd[:2]) + ": " + str(r)
        return time.time() - t
    for label, m, cmd, do in (
            ("a list", "^GET /drive/v3/files\\?.*1sub", ["gio", "list", URI + "/Sub"], {}), ("a download", "/1big\\?.*media", ["gio", "cat", URI + "/big"], {}),
            ("a download, half way", "/1big\\?.*media", ["gio", "cat", URI + "/big"], {"rate": 1000}), ("the start of an upload", "^POST /upload", ["gio", "copy", "/tmp/big", URI + "/Sub/up"], {}),
            ("an upload, half way", "^PUT /upload", ["gio", "copy", "/tmp/big", URI + "/Sub/up"], {"stall_after": MB}), ("a delete", "^(DELETE|PATCH) /drive/v3/files/1big", ["gio", "remove", URI + "/big"], {}),
            ("a new folder", "^POST /drive/v3/files", ["gio", "mkdir", URI + "/Sub/N"], {}), ("a rename", "^PATCH /drive", ["gio", "rename", URI + "/big", "large"], {}), ("a list refused for long (429)", "^GET /drive/v3/files\\?.*1sub", ["gio", "list", URI + "/Sub"], {"status": 429, "reason": "rateLimitExceeded"})):
        fresh(); local("big", os.urandom(9 * MB))
        rule(m, times=20 if "status" in do else 1, **(do if "rate" in do or "status" in do else do | {"hang": 40}))
        p = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL); time.sleep(1)
        t = others()
        case("%s hangs: the rest of the drive goes on" % label, isinstance(t, float) and t < 8, t)
        p.send_signal(signal.SIGINT); time.sleep(0.5); p.kill()
    fresh(); rule("^GET /drive/v3/files\\?.*1sub", hang=40)
    q = subprocess.Popen(["gio", "monitor", "-d", URI + "/Sub"], stdout=subprocess.DEVNULL); p = subprocess.Popen(["gio", "list", URI + "/Sub"], stderr=subprocess.DEVNULL); time.sleep(1)
    q2 = subprocess.Popen(["gio", "monitor", "-d", URI + "/Sub"], stdout=subprocess.DEVNULL); t = others()
    case("a folder that hangs is watched, as Files does: the rest goes on", isinstance(t, float) and t < 8, t)
    r = sh(["gio", "mount", "-u", "-f", MOUNT], 30)
    for x in (p, q, q2):
        x.kill()
    say("unmounting all the same while a list hangs", r[0] == 0 and r[2] < 5, r)
    # Several at once: gvfs has ten workers.
    fresh(); rule("/1big\\?.*media", times=8, hang=40)
    ps = [subprocess.Popen(["gio", "cat", URI + "/big"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) for _ in range(6)]; time.sleep(1); t = others()
    case("six downloads hang: the rest goes on", isinstance(t, float) and t < 8, t)
    for p in ps:
        p.kill()
    fresh(); ps = [subprocess.Popen([sys.executable, "-c", "import time\nfrom gi.repository import Gio\ns = Gio.File.new_for_uri(%r).read(None)\ns.read_bytes(1000, None)\ntime.sleep(99)" % gfile("big").get_uri()]) for _ in range(12)]; time.sleep(3); t = others()
    case("twelve files open for reading: the rest goes on", isinstance(t, float) and t < 8, t)
    for p in ps:
        p.kill()
    fresh(); ctl("/norules"); rule("^PUT /upload", stall_after=MB, hang=60)
    c, done, t = Gio.Cancellable(), [], time.time()
    th = threading.Thread(target=lambda: done.append(attempt(lambda: gfile("a").replace_contents(os.urandom(5 * MB), None, False, 0, c))), daemon=True); th.start(); th.join(3); c.cancel(); t = time.time(); th.join(40)
    case("Cancel ends a save that hangs", time.time() - t < 5 and done and done[0], (time.time() - t, done)); time.sleep(1)
    case("  ... and the old file stays", content("1a") == sha("a"), content("1a"))


def t_limits():
    """Google has had too many requests, or has a bad moment."""
    for label, do in (("429", {"status": 429, "reason": "rateLimitExceeded"}), ("403 userRateLimitExceeded", {"status": 403, "reason": "userRateLimitExceeded"}), ("503", {"status": 503})):
        for what, m, cmd in (("a list", "^GET /drive/v3/files\\?", ["gio", "list", URI]), ("a file's contents", "alt=media", ["gio", "cat", URI + "/a"]), ("a save", "^PATCH /upload", ["gio", "copy", "/tmp/n", URI + "/a"]),
                             ("moving to the trash", "^PATCH /drive", ["gio", "trash", URI + "/a"])):
            ctl("/reset"); put("a", "1a", "a"); start(what != "a list"); local("n", "n"); rule(m, **do); r = sh(cmd)
            case("one %s for %s: asked again" % (label, what), r[0] == 0, r)


def t_protocol():
    """The merge request's author saw libsoup crash over HTTP/2 when Google broke a request off, so all goes over HTTP/1.1."""
    ctl("/reset"); put("Dir", "1dir", mime=FOLDER); put("in", "1in", "in", parent="1dir"); put("a", "1a", "a"); start(); new = os.urandom(3 * MB)
    rule("/1a\\?.*media", hang=2); rule("^GET /drive/v3/files\\?.*1dir", hang=2); r = sh(["gio", "cat", URI + "/a"]), sh(["gio", "list", URI + "/Dir"])
    case("a request that is broken off without an answer: an error, or asked again", all(x[0] != 0 or x[1] == want for x, want in zip(r, ("a", "in"))), r)
    rule("^PATCH /upload", status=503); rule("^PUT /upload", times=2, status=503); e = save("a", new)
    case("a save that is refused three times and asked again", e is None and content("1a") == sha(new), e)
    ctl("/tokens", revoke=True); r = sh(["gio", "cat", URI + "/Dir/in"])
    case("a request with an old token, asked again with a new one", r[:2] == (0, "in"), r)
    if os.path.exists("/tmp/protocols"):
        other = [l.split("?")[0] for l in open("/tmp/protocols") if "/drive/v3/" in l and not l.rstrip().endswith("HTTP/1.1")]
        say("all of that over HTTP/1.1", not other, other[:9])


def t_stress():
    """Eight programs and four watchers at once, while Google now and then fails."""
    import random
    from concurrent.futures import ThreadPoolExecutor
    for label, faults in (("a good day", False), ("a bad day", True)):
        ctl("/reset"); [put(d, "1" + d, mime=FOLDER) for d in "ABCD"]; start(); end = time.time() + 40
        if faults:
            for _ in range(15):
                rule("^GET /drive/v3/files", status=429, reason="rateLimitExceeded"); rule("^PUT /upload", cut_after=1000); rule("alt=media", cut_after=100); rule("^PATCH /drive", status=503); rule("^POST /upload", lost=True)
        def watch(d):
            loop = GLib.MainContext.new(); loop.push_thread_default(); n = 0
            while time.time() < end:
                try:
                    m = gfile(d).monitor_directory(0, None)
                except GLib.Error:
                    if stuck.is_set():
                        break
                    raise
                for _ in range(5):
                    loop.iteration(False); time.sleep(0.02)
                m.cancel(); n += 1
            return n, []
        def work(k):
            r, done, bad = random.Random(k), 0, []
            while time.time() < end:
                name, data = "%s/w%d-%d" % (r.choice("ABCD"), k, done), os.urandom(r.choice((0, 100, 70000, 900000))); done += 1
                e = attempt(lambda: gfile(name).replace_contents(data, None, False, 0, None))
                if e:
                    bad += [] if faults else [e]
                    continue
                try:
                    if gfile(name).load_contents(None)[1] != data:
                        bad.append("other bytes in " + name)
                    list(gfile(name[0]).enumerate_children("standard::*", 0, None))
                    if done % 3 == 0:
                        gfile(name).delete(None)
                    elif done % 3 == 1:
                        gfile(name).move(gfile(name + "m"), 0, None, None)
                except GLib.Error as x:
                    bad += [] if faults else [x.message]
            return done, bad
        stuck = threading.Event()
        limit = threading.Timer(90, lambda: (stuck.set(), sh("pkill -9 -x gvfsd-google"))); limit.start()
        with ThreadPoolExecutor(12) as x:
            ws = [x.submit(watch, d) for d in "ABCD"] + [x.submit(work, k) for k in range(8)]; rs = [w.result() for w in ws]
        limit.cancel()
        if stuck.is_set():
            say("many programs at once, %s" % label, False, "the backend answered nobody any more"); continue
        rss = sh("grep VmRSS /proc/%s/status" % (daemon() or ["self"])[0])[1]
        case("many programs at once, %s" % label, not any(b for _, b in rs), ([b[:2] for _, b in rs if b], "%d saves" % sum(n for n, _ in rs[4:]), rss))


TESTS = {k[2:]: v for k, v in list(globals().items()) if k.startswith("t_")}
if __name__ == "__main__":
    for n in [a for a in sys.argv[1:] if a != "-v"] or TESTS:
        print("==", n, flush=True)
        try:
            TESTS[n]()
        except Exception as e:
            say("the test %s broke off" % n, False, "%s: %s, line %s" % (type(e).__name__, e, e.__traceback__.tb_next and e.__traceback__.tb_next.tb_lineno))
    found = [f for f in os.listdir("/tmp") if f.startswith("sanitizer")]
    for f in found:
        print(open("/tmp/" + f, errors="replace").read()[:6000])
    bad = [w for w, g in results if g is False]
    print("\n%d ok, %d bad, %d noted%s" % (sum(g is True for _, g in results), len(bad), sum(g is None for _, g in results), ", %d reports of the sanitizers" % len(found) if found else ""))
    sys.exit(bool(bad or found))
