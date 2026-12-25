"""A small WebDAV share for test.py, in memory, with faults on demand, on port 8080 of the container."""
import functools, hashlib, http.server, threading, urllib.parse
from xml.sax.saxutils import escape

files = {}
# What happens to the next saves: None, "start" (refused at once), "middle" (the connection breaks half way)
# or "end" (all of it arrives, and there is no room for it).
fault = {"now": None}


class Dav(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def answer(self, status, body=b"", **headers):
        self.send_response(status)
        for k, v in headers.items():
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def handle_one(self):
        name = urllib.parse.unquote(urllib.parse.urlsplit(self.path).path).strip("/")
        left = int(self.headers.get("Content-Length") or 0)
        if self.command == "PUT" and fault["now"] in ("start", "middle"):
            self.rfile.read(left // 2 if fault["now"] == "middle" else 0)
            self.close_connection = True
            return self.answer(503) if fault["now"] == "start" else self.connection.close()
        body = self.rfile.read(left)
        if self.command == "OPTIONS":
            return self.answer(200, DAV="1", Allow="OPTIONS, PROPFIND, GET, HEAD, PUT, DELETE, MOVE")
        if self.command == "PUT":
            if fault["now"] == "end":
                return self.answer(507)
            new = name not in files
            files[name] = body
            return self.answer(201 if new else 204)
        if self.command == "PROPFIND" and not name:
            return self.list([""] + (sorted(files) if self.headers.get("Depth") == "1" else []))
        if name not in files:
            return self.answer(404)
        if self.command == "PROPFIND":
            return self.list([name])
        if self.command == "DELETE":
            del files[name]
        if self.command == "MOVE":
            to = urllib.parse.unquote(urllib.parse.urlsplit(self.headers["Destination"]).path).strip("/")
            if to in files and self.headers.get("Overwrite") == "F":
                return self.answer(412)
            files[to] = files.pop(name)
        if self.command in ("GET", "HEAD"):
            return self.answer(200, files[name])
        self.answer(204)

    def list(self, names):
        def one(n):
            prop = "<D:resourcetype/><D:getcontentlength>%d</D:getcontentlength><D:getetag>\"%s\"</D:getetag>" % (
                len(files[n]), hashlib.md5(files[n]).hexdigest()) if n else "<D:resourcetype><D:collection/></D:resourcetype>"
            return "<D:response><D:href>/%s</D:href><D:propstat><D:prop>%s</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>" % (
                escape(urllib.parse.quote(n)), prop)
        self.answer(207, ("<?xml version=\"1.0\"?><D:multistatus xmlns:D=\"DAV:\">%s</D:multistatus>" % "".join(map(one, names))).encode(),
                    **{"Content-Type": "application/xml; charset=utf-8"})

    do_OPTIONS = do_PROPFIND = do_GET = do_HEAD = do_PUT = do_DELETE = do_MOVE = handle_one


@functools.cache
def start():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 8080), Dav)
    threading.Thread(target=server.serve_forever, daemon=True).start()
