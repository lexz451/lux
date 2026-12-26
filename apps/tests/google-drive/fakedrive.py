#!/usr/bin/python3 -I
"""A pretend Google Drive v3 server for test.py, with faults on demand. Only for a container
without a network: it answers in Google's name.

The port it is told (TLS): www.googleapis.com and oauth2.googleapis.com, with HTTP/1.1.
Port 9999 (plain, control): POST /rule  {"match": regex on "METHOD path?query", "do": ..., "times": n}
                            POST /put {"name","parent","text"|"size"}, /edit {"id","text"|"size"}, /set {"id",...},
                                 /lag {"seconds"} (lists tell how it was then), /reset, /tokens
                            GET /state, /log
"do" is one of: {"status": 429, "reason": "rateLimitExceeded"}, {"hang": seconds}, {"cut_after": bytes},
{"rate": bytes per second}, {"early": status} (answer before reading the body), {"lost": true} (do it, drop the answer),
{"body": text}, {"short": bytes} (send or store only so many, and call it whole), {"spoil": true} (send or store other
bytes, as many), {"keep": bytes} (take only so many of a piece, and say so), {"without": id} (a list that leaves this
file out, and says that it isn't complete to who asks for "incompleteSearch").

What is only read in Google's documentation, and not seen from a real account: the lag of the lists, that a file in a
trashed folder counts as trashed, and that headRevisionId stays the same when only the name changes.
"""
import copy, datetime, hashlib, http.server, json, os, re, ssl, sys, threading, time, urllib.parse, uuid

if not os.path.exists("/run/.containerenv") or os.path.exists("/run/.toolboxenv"):
    raise SystemExit("only inside a throwaway container")

ROOT = "0AFakeRootFolderUk9PVA"
ME = {"displayName": "Test Person", "emailAddress": "tester@example.com"}
FOLDER = "application/vnd.google-apps.folder"
lock = threading.RLock()
files, sessions, rules, log = {}, {}, [], []
# GNOME Online Accounts keeps a token that is good for more than ten minutes.
tokens = {"good": set(), "expires_in": 300, "issued": 0}
counter = [0]
version = [0]
lag = [0]


def now():
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"


def new(name, parent=ROOT, mime="application/octet-stream", data=None, fid=None, **extra):
    with lock:
        counter[0] += 1
        fid = fid or "1%05d%s" % (counter[0], uuid.uuid4().hex[:22])
        f = {"id": fid, "name": name, "mimeType": mime, "parents": [parent], "createdTime": now(),
             "modifiedTime": now(), "ownedByMe": True, "owners": [ME], "trashed": False,
             "webViewLink": "https://drive.google.com/file/d/%s/view" % fid,
             "iconLink": "https://drive-thirdparty.googleusercontent.com/16/type/" + mime, "revisions": []}
        f.update(extra)
        files[fid] = f
        if data is not None:
            put_data(f, data)
        else:
            changed(f)
        return f


def changed(f):
    version[0] += 1
    f["version"] = str(version[0])
    # What a list that lags still says.
    f.setdefault("past", []).append((time.time(), copy.deepcopy({k: v for k, v in f.items() if k not in ("data", "past", "revisions")})))


def put_data(f, data):
    f["data"] = data
    f["size"], f["md5Checksum"] = str(len(data)), hashlib.md5(data).hexdigest()
    f["headRevisionId"] = "0B" + uuid.uuid4().hex
    f["modifiedTime"] = now()
    f["revisions"].append({"size": len(data), "sha256": hashlib.sha256(data).hexdigest(), "at": time.time()})
    changed(f)


def in_trash(f):
    """Also when a folder it is in was trashed."""
    return f["trashed"] or any(in_trash(files[p]) for p in f["parents"] if p in files)


def public(f, fields, trashed=None):
    """Only what the request asked for, as Google does; without a wish that is nearly nothing."""
    keys = ("id", "name", "mimeType", "parents", "createdTime", "modifiedTime", "ownedByMe", "owners",
            "webViewLink", "iconLink", "sharedWithMeTime", "shortcutDetails", "driveId", "size", "md5Checksum",
            "headRevisionId", "version", "capabilities", "explicitlyTrashed")
    out = {k: f[k] for k in keys if k in f} | {"trashed": in_trash(f) if trashed is None else trashed}
    m = re.search(r"files\((.*)\)", fields or "")
    wish = (m[1] if m else fields or "id,name,mimeType").split(",")
    return out if wish == ["*"] else {k: v for k, v in out.items() if k in [w.split("(")[0].split("/")[0] for w in wish]}


def fill(n, seed=b"x"):
    block = hashlib.sha256(seed).digest() * 32768
    return (block * (n // len(block) + 1))[:n]


class Drop(Exception):
    pass


class API(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "fakedrive"

    def log_message(self, *a):
        pass

    def answer(self, status, obj=None, headers=(), raw=None, ctype="application/json; charset=UTF-8"):
        body = raw if raw is not None else (json.dumps(obj).encode() if obj is not None else b"")
        if self.command == "GET" and self.rule:
            body = self.bad(body)
        self.entry["status"] = status
        if self.rule and self.rule.get("lost"):
            raise Drop
        self.send_response(status)
        if status != 204:
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(body)))
        for k, v in headers:
            self.send_header(k, v)
        self.end_headers()
        if self.command == "HEAD":
            return
        cut, rate = (self.rule or {}).get("cut_after"), (self.rule or {}).get("rate")
        if cut is not None and self.command == "GET":
            self.wfile.write(body[:cut]); self.wfile.flush()
            raise Drop
        if rate and self.command == "GET":
            step = max(1024, rate // 10)
            for i in range(0, len(body), step):
                self.wfile.write(body[i:i + step]); time.sleep(step / rate)
        else:
            for i in range(0, len(body), 1 << 18):
                self.wfile.write(body[i:i + (1 << 18)])

    def bad(self, data):
        """What the rules "short" and "spoil" make of a file."""
        if "short" in self.rule:
            return data[:self.rule["short"]]
        return data[:-1] + bytes([data[-1] ^ 1]) if "spoil" in self.rule and data else data

    def fail(self, status, reason, message=None, domain="global"):
        self.answer(status, {"error": {"code": status, "message": message or reason,
                                       "errors": [{"domain": domain, "reason": reason, "message": message or reason}]}})

    def pieces(self):
        """The request body, as it comes; an incomplete one ends in Drop."""
        if self.headers.get("Transfer-Encoding", "").lower() == "chunked":
            while True:
                line = self.rfile.readline()
                if not line.endswith(b"\n"):
                    raise Drop
                n = int(line.split(b";")[0], 16)
                data = self.rfile.read(n) if n else b""
                if len(data) < n:
                    raise Drop
                self.rfile.readline()
                if not n:
                    return
                yield data
        else:
            left = int(self.headers.get("Content-Length") or 0)
            while left:
                data = self.rfile.read(min(left, 1 << 16))
                if not data:
                    raise Drop
                left -= len(data)
                yield data

    def body(self):
        out, cut, rate = [], (self.rule or {}).get("cut_after"), (self.rule or {}).get("rate")
        got = 0
        for p in self.pieces():
            out.append(p); got += len(p)
            self.entry["received"] = got
            if cut is not None and got >= cut:
                raise Drop
            if rate:
                time.sleep(len(p) / rate)
            if self.rule and "stall_after" in self.rule and got >= self.rule["stall_after"]:
                time.sleep(self.rule.get("hang", 3600))
                raise Drop
        return b"".join(out)

    def handle_one(self):
        self.rule = None
        url = urllib.parse.urlsplit(self.path)
        self.q = dict(urllib.parse.parse_qsl(url.query, keep_blank_values=True))
        path = urllib.parse.unquote(url.path)
        host = self.headers.get("Host", "")
        self.entry = {"at": round(time.time(), 3), "what": self.command + " " + self.path, "host": host,
                      "range": self.headers.get("Range"), "te": self.headers.get("Transfer-Encoding"),
                      "len": self.headers.get("Content-Length"), "ifmatch": self.headers.get("If-Match")}
        with lock:
            log.append(self.entry)
            for r in rules:
                if r["times"] and re.search(r["match"], self.command + " " + self.path):
                    if r.get("skip"):
                        r["skip"] -= 1
                        continue
                    r["times"] -= 1
                    self.rule = r["do"]
                    self.entry["rule"] = r["do"]
                    break
        try:
            r = self.rule or {}
            if "early" in r:
                self.close_connection = True
                return self.fail(r["early"], "backendError")
            if "hang" in r and "stall_after" not in r:
                time.sleep(r["hang"])
                if not r.get("then"):
                    raise Drop
            if "status" in r:
                self.body()
                return self.fail(r["status"], r.get("reason", "backendError"), r.get("message"), r.get("domain", "usageLimits"))
            if "body" in r:
                self.body()
                return self.answer(200, raw=r["body"].encode())
            if host.startswith("oauth2.") or path == "/token":
                return self.token()
            if host.startswith(("drive-thirdparty", "lh3")):
                return self.answer(404, raw=b"", ctype="text/plain")
            # GNOME Online Accounts puts it into the address when an account is added.
            token = self.headers.get("Authorization", "")[7:] or self.q.get("access_token")
            if "upload_id" not in self.q and token not in tokens["good"]:
                self.body()
                return self.fail(401, "authError", "Invalid Credentials")
            if path == "/oauth2/v2/userinfo":
                self.body()
                return self.answer(200, {"email": ME["emailAddress"]})
            self.route(path)
        except Drop:
            self.entry.setdefault("status", "connection dropped")
            self.close_connection = True
            try:
                self.connection.close()
            except OSError:
                pass
        except (BrokenPipeError, ConnectionResetError, ssl.SSLError, OSError) as e:
            self.entry["status"] = "client went away: " + type(e).__name__
            self.close_connection = True

    do_GET = do_POST = do_PATCH = do_PUT = do_DELETE = handle_one

    def token(self):
        form = dict(urllib.parse.parse_qsl(self.body().decode()))
        with lock:
            tokens["issued"] += 1
            t = "ya29.fake%d" % tokens["issued"]
            tokens["good"].add(t)
        self.entry["form"] = {k: v for k, v in form.items() if k in ("grant_type", "scope")}
        self.answer(200, {"access_token": t, "expires_in": tokens["expires_in"], "token_type": "Bearer"})

    def find(self, fid):
        fid = ROOT if fid == "root" else fid
        f = files.get(fid)
        if f is None:
            self.fail(404, "notFound", "File not found: %s." % fid)
        return f

    def parents(self, meta):
        return ROOT if (meta.get("parents") or ["root"])[0] == "root" else meta["parents"][0]

    def route(self, path):
        c = self.command
        if path == "/drive/v3/about":
            used = sum(len(f.get("data", b"")) for f in files.values())
            return self.answer(200, {"storageQuota": {"limit": str(15 << 30), "usage": str(used)}})
        if path == "/drive/v3/drives":
            return self.answer(200, {"drives": []})
        if path == "/drive/v3/files" and c == "GET":
            return self.listing()
        if path == "/drive/v3/files" and c == "POST":
            meta = json.loads(self.body())
            return self.answer(200, public(new(meta["name"], self.parents(meta), meta.get("mimeType", "application/octet-stream")), self.q.get("fields")))
        m = re.fullmatch(r"/drive/v3/files/([^/]+)(/copy|/export)?", path)
        if m:
            return self.one(m[1], m[2])
        m = re.fullmatch(r"/upload/drive/v3/files(?:/([^/]+))?", path)
        if m:
            return self.upload(m[1])
        self.body()
        self.fail(404, "notFound")

    def listing(self):
        q = self.q.get("q", "")
        m = re.match(r"'([^']+)' in parents and trashed = false", q)
        with lock:
            seen = [f for f in files.values() if not in_trash(f)]
            if lag[0]:
                then = [[p for t, p in f["past"] if t <= time.time() - lag[0]][-1:] for f in files.values()]
                seen = [p[0] for p in then if p and not p[0]["trashed"]]
            if m:
                pid = ROOT if m[1] == "root" else m[1]
                hits = [f for f in seen if pid in f["parents"] and f["id"] != ROOT]
            elif q.startswith("sharedWithMe"):
                hits = [f for f in seen if "sharedWithMeTime" in f]
            else:
                return self.fail(400, "invalid", "Invalid Value")
            start, size = int(self.q.get("pageToken", 0)), min(int(self.q.get("pageSize", 100)), 1000)
            out = {"files": [public(f, self.q.get("fields"), False) for f in hits[start:start + size]]}
            if start + size < len(hits):
                out["nextPageToken"] = str(start + size)
            if self.rule and "without" in self.rule:
                out["files"] = [f for f in out["files"] if f["id"] != self.rule["without"]]
                if "incompleteSearch" in self.q.get("fields", ""):
                    out["incompleteSearch"] = True
        self.answer(200, out)

    def one(self, fid, sub):
        c = self.command
        body = self.body()
        f = self.find(fid)
        if f is None:
            return
        if sub == "/export":
            return self.answer(200, raw=("exported %s as %s\n" % (f["name"], self.q["mimeType"])).encode(), ctype=self.q["mimeType"])
        if sub == "/copy":
            meta = json.loads(body)
            return self.answer(200, public(new(meta.get("name", f["name"]), self.parents(meta), f["mimeType"], f.get("data")), self.q.get("fields")))
        if c == "GET" and self.q.get("alt") == "media":
            if "data" not in f:
                return self.fail(403, "fileNotDownloadable", "Only files with binary content can be downloaded.")
            data, m = f["data"], re.fullmatch(r"bytes=(\d+)-(\d*)", self.headers.get("Range") or "")
            if m:
                a = int(m[1])
                if a >= len(data):
                    return self.fail(416, "requestedRangeNotSatisfiable")
                return self.answer(206, raw=data[a:], ctype=f["mimeType"],
                                   headers=[("Content-Range", "bytes %d-%d/%d" % (a, len(data) - 1, len(data)))])
            return self.answer(200, raw=data, ctype=f["mimeType"])
        if c == "GET":
            return self.answer(200, public(f, self.q.get("fields")))
        if c == "PATCH":
            meta = json.loads(body or b"{}")
            with lock:
                up = files.get(ROOT if self.q.get("addParents") == "root" else self.q.get("addParents"))
                while up:
                    if up is f:
                        return self.fail(403, "cannotAddParent", "A folder can't go into itself.")
                    up = files.get(up["parents"][0]) if up["parents"] else None
                if meta.get("trashed"):
                    # Only who owns a file can, or whom a shared drive lets.
                    if not f.get("capabilities", {}).get("canTrash", f["ownedByMe"] or "driveId" in f):
                        return self.fail(403, "insufficientFilePermissions", "The user does not have sufficient permissions for this file.")
                    f["trashed"] = True
                if "name" in meta:
                    f["name"] = meta["name"]
                add, rm = self.q.get("addParents"), self.q.get("removeParents")
                if rm:
                    f["parents"] = [p for p in f["parents"] if p not in [ROOT if x == "root" else x for x in rm.split(",")]]
                if add:
                    f["parents"] = [ROOT if add == "root" else add]
                if meta or add or rm:
                    changed(f)
            return self.answer(200, public(f, self.q.get("fields")))
        if c == "DELETE":
            with lock:
                gone = [fid]
                while gone:
                    x = gone.pop()
                    log.append({"deleted for good": files[x]["name"], "id": x})
                    del files[x]
                    gone += [k for k, v in files.items() if x in v["parents"]]
            return self.answer(204)
        self.fail(405, "methodNotAllowed")

    def upload(self, fid):
        kind = self.q.get("uploadType")
        if fid and self.find(fid) is None:
            return
        if "upload_id" in self.q:
            s = sessions.get(self.q["upload_id"])
            data = self.body()
            if s is None:
                return self.fail(404, "notFound")
            if "done" in s:
                # Asked again, as when the answer got lost: the file it became.
                return self.answer(200, public(files[s["done"]], self.q.get("fields")))
            m = re.match(r"bytes (\d+)-(\d+)/(\d+|\*)", self.headers.get("Content-Range") or "")
            if m:
                # In pieces: 308 says how much is here, and the file is made when the whole is.
                a, b, last = int(m[1]), int(m[2]), m[3] != "*"
                if a > len(s["data"]) or b - a + 1 != len(data) or not data or (not last and len(data) % (256 << 10)):
                    return self.fail(400, "badRequest", "A piece that doesn't fit")
                s["data"] = s["data"][:a] + data[:(self.rule or {}).get("keep")]
                if not last or len(s["data"]) < int(m[3]):
                    return self.answer(308, raw=b"", headers=[("Range", "bytes=0-%d" % (len(s["data"]) - 1))])
                data = s["data"]
            return self.store(s["fid"], s["meta"], data, s)
        if kind == "resumable":
            meta = json.loads(self.body() or b"{}")
            uid = uuid.uuid4().hex
            sessions[uid] = {"fid": fid, "meta": meta, "data": b""}
            return self.answer(200, headers=[("Location", "https://www.googleapis.com%s&upload_id=%s" % (self.path, uid))], raw=b"")
        if kind == "multipart":
            raw = self.body()
            b = re.search(r'boundary="?([^";]+)', self.headers["Content-Type"])[1].encode()
            parts = raw.split(b"--" + b)
            meta = json.loads(parts[1].split(b"\r\n\r\n", 1)[1])
            return self.store(fid, meta, parts[2].split(b"\r\n\r\n", 1)[1][:-2])
        self.fail(400, "badRequest")

    def store(self, fid, meta, data, session=None):
        if self.rule:
            data = self.bad(data)
        with lock:
            if fid:
                f = files[fid]
                f["mimeType"] = meta.get("mimeType", f["mimeType"])
                if "name" in meta:
                    f["name"] = meta["name"]
                put_data(f, data)
            else:
                f = new(meta.get("name", "Untitled"), self.parents(meta), meta.get("mimeType", "application/octet-stream"), data)
            if session:
                session["done"] = f["id"]
            self.entry["stored"] = f["revisions"][-1] | {"name": f["name"], "id": f["id"], "update": bool(fid)}
        self.answer(200, public(f, self.q.get("fields")))


class Control(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def say(self, obj):
        raw = json.dumps(obj, indent=1).encode()
        self.send_response(200); self.send_header("Content-Length", str(len(raw))); self.end_headers(); self.wfile.write(raw)

    def do_GET(self):
        with lock:
            if self.path == "/log":
                return self.say(log)
            self.say([{k: v for k, v in f.items() if k in ("id", "name", "parents", "mimeType", "revisions")} | {"trashed": in_trash(f)} for f in files.values() if f["id"] != ROOT])

    def do_POST(self):
        a = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
        data = a["text"].encode() if "text" in a else fill(a["size"], a.get("name", "e").encode()) if "size" in a else None
        with lock:
            if self.path == "/rule":
                rules.append({"match": a["match"], "do": a["do"], "times": a.get("times", 1), "skip": a.get("skip", 0)})
            elif self.path == "/norules":
                rules.clear()
            elif self.path == "/nolog":
                log.clear()
            elif self.path == "/put":
                f = new(a["name"], a.get("parent", ROOT), a.get("mime", "application/octet-stream"), data, a.get("id"), **a.get("extra", {}))
                return self.say(f["id"])
            elif self.path == "/edit":
                put_data(files[a["id"]], data)
                return self.say(files[a["id"]]["revisions"][-1])
            elif self.path == "/set":
                f = files[a.pop("id")]
                f.update(a)
                changed(f)
            elif self.path == "/lag":
                lag[0] = a["seconds"]
            elif self.path == "/tokens":
                if a.get("revoke"):
                    tokens["good"].clear()
            elif self.path == "/reset":
                files.clear(); rules.clear(); log.clear(); sessions.clear(); lag[0] = 0
                tokens["good"].update("ya29.fake%d" % i for i in range(1, tokens["issued"] + 1))
                new("My Drive", "", FOLDER, fid=ROOT)
        self.say("ok")


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True
    request_queue_size = 64

    def handle_error(self, request, address):
        pass


if __name__ == "__main__":
    new("My Drive", "", FOLDER, fid=ROOT)
    api = Server(("127.0.0.1", int(sys.argv[1])), API)
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    tls.load_cert_chain("/etc/fakedrive/server.pem")
    tls.set_alpn_protocols(["http/1.1"])
    # The handshake belongs in the connection's own thread.
    api.socket = tls.wrap_socket(api.socket, server_side=True, do_handshake_on_connect=False)
    threading.Thread(target=api.serve_forever, daemon=True).start()
    Server(("127.0.0.1", 9999), Control).serve_forever()
