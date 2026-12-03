#!/usr/bin/env python3
"""Mock Mailcoach server for the testbed (FAKE token only).

Endpoints (127.0.0.1:18081):
  POST /api/transactional-mails/send   -> {"uuid": "mock-mail-uuid"}
  GET  /api/email-lists               -> paginated lists
  POST /api/email-lists               -> create list
  GET  /api/email-lists/{uuid}/subscribers
  POST /api/email-lists/{uuid}/subscribers
  POST /api/campaigns                 -> create campaign
  POST /api/campaigns/{uuid}/send     -> send campaign
  POST /api/campaigns/{uuid}/send-test

Usage: python3 mock-mailcoach.py [port]
"""
import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

LISTS = [{"uuid": "list-1", "name": "Testbed List", "default_from_email": "noreply@testbed.local"}]
SUBSCRIBERS = {}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        sys.stderr.write("[mock-mailcoach] %s\n" % args[0] % args[1:])

    def _json(self, obj, status=200):
        data = json.dumps(obj).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def _read(self):
        length = int(self.headers.get("Content-Length", 0))
        return json.loads(self.rfile.read(length).decode() or "{}")

    def do_GET(self):
        if self.path.startswith("/api/email-lists"):
            parts = self.path.strip("/").split("/")
            if len(parts) == 4 and parts[3] == "subscribers":
                self._json({"data": SUBSCRIBERS.get(parts[2], []), "meta": {}})
            else:
                self._json({"data": LISTS, "links": {}, "meta": {"total": len(LISTS)}})
        else:
            self.send_response(404)
            self.end_headers()

    def do_POST(self):
        if self.path == "/api/transactional-mails/send":
            body = self._read()
            self._json({"uuid": "mock-mail-uuid", "to": body.get("to")})
        elif self.path == "/api/email-lists":
            body = self._read()
            new = {"uuid": "list-new", "name": body.get("name", "New List")}
            LISTS.append(new)
            self._json(new, status=201)
        elif self.path.startswith("/api/email-lists/") and self.path.endswith("/subscribers"):
            uuid = self.path.strip("/").split("/")[2]
            body = self._read()
            sub = {"uuid": "sub-1", "email": body.get("email"), "tags": body.get("tags", [])}
            SUBSCRIBERS.setdefault(uuid, []).append(sub)
            self._json(sub, status=201)
        elif self.path == "/api/campaigns":
            body = self._read()
            self._json({"uuid": "camp-1", "name": body.get("name")}, status=201)
        elif "/api/campaigns/" in self.path and self.path.endswith("/send"):
            self._json({"uuid": "camp-1", "status": "sending"})
        elif "/api/campaigns/" in self.path and self.path.endswith("/send-test"):
            self._json({"uuid": "camp-1", "status": "test-sent"})
        else:
            self.send_response(404)
            self.end_headers()


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 18081
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
