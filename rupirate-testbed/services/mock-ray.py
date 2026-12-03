#!/usr/bin/env python3
"""Mock Ray server: the real Ray desktop app listens for HTTP POSTs on
127.0.0.1:23517 (rupirate-ray posts JSON payloads with reqwest). This mock
records every POST body to ray-captured.jsonl and answers 200.

Run it before hitting a page that calls ray() (e.g. /tools).

Usage: python3 mock-ray.py
"""
import json
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer

LOG = "ray-captured.jsonl"


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length) if length else b""
        try:
            obj = json.loads(body.decode())
        except Exception:
            obj = {"raw": body.decode(errors="replace")}
        with open(LOG, "a") as f:
            f.write(json.dumps(obj) + "\n")
        sys.stderr.write(f"[mock-ray] captured: {obj}\n")
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"ok")

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    HTTPServer(("127.0.0.1", 23517), Handler).serve_forever()
