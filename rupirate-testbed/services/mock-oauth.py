#!/usr/bin/env python3
"""Mock OAuth 2.0 provider for the testbed (FAKE credentials only).

Endpoints (all on 127.0.0.1:18080):
  GET  /oauth/authorize?client_id&redirect_uri&state&code_challenge...
       -> redirects to redirect_uri with ?code=mock-code-123&state=...
  POST /oauth/token (grant_type=authorization_code or refresh_token)
       -> {"access_token": "mock-access-token", "token_type": "Bearer",
           "expires_in": 3600, "refresh_token": "mock-refresh-token",
           "id_token": <unsigned JWT with fake claims>}
  GET  /oauth/userinfo (Authorization: Bearer mock-access-token)
       -> fake user profile.

Usage: python3 mock-oauth.py [port]
"""
import json
import sys
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

FAKE_USER = {
    "sub": "mock-user-1",
    "name": "Mock User",
    "preferred_username": "mockuser",
    "email": "mock@testbed.local",
    "email_verified": True,
    "picture": "https://example.com/avatar.png",
}


def b64url(data: bytes) -> str:
    import base64
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def fake_id_token() -> str:
    header = b64url(json.dumps({"alg": "none", "typ": "JWT"}).encode())
    payload = b64url(json.dumps({
        "iss": "http://127.0.0.1:18080",
        "sub": FAKE_USER["sub"],
        "aud": "testbed-client",
        "name": FAKE_USER["name"],
        "email": FAKE_USER["email"],
        "email_verified": True,
    }).encode())
    return f"{header}.{payload}."


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        sys.stderr.write("[mock-oauth] %s\n" % args[0] % args[1:])

    def do_GET(self):
        parsed = urllib.parse.urlparse(self.path)
        if parsed.path == "/oauth/authorize":
            qs = urllib.parse.parse_qs(parsed.query)
            redirect = qs.get("redirect_uri", ["http://127.0.0.1:8000/auth/mock/callback"])[0]
            state = qs.get("state", [""])[0]
            target = f"{redirect}?code=mock-code-123&state={urllib.parse.quote(state)}"
            self.send_response(302)
            self.send_header("Location", target)
            self.end_headers()
        elif parsed.path == "/oauth/userinfo":
            self._json(FAKE_USER)
        else:
            self.send_response(404)
            self.end_headers()

    def do_POST(self):
        parsed = urllib.parse.urlparse(self.path)
        if parsed.path == "/oauth/token":
            length = int(self.headers.get("Content-Length", 0))
            body = self.rfile.read(length).decode()
            params = urllib.parse.parse_qs(body)
            grant = params.get("grant_type", [""])[0]
            if grant not in ("authorization_code", "refresh_token"):
                self._json({"error": "unsupported_grant_type"}, status=400)
                return
            self._json({
                "access_token": "mock-access-token",
                "token_type": "Bearer",
                "expires_in": 3600,
                "refresh_token": "mock-refresh-token",
                "id_token": fake_id_token(),
                "scope": "openid profile email",
            })
        else:
            self.send_response(404)
            self.end_headers()

    def _json(self, obj, status=200):
        data = json.dumps(obj).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 18080
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
