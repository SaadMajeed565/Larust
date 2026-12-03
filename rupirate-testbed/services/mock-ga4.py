#!/usr/bin/env python3
"""Mock GA4 Data API server for the testbed (FAKE token only).

Endpoint (127.0.0.1:18082):
  POST /v1beta/properties/{id}:runReport
       -> a minimal runReport response with daily activeUsers/screenPageViews
          (or pagePath/pageTitle rows when those dimensions are requested).

Usage: python3 mock-ga4.py [port]
"""
import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        sys.stderr.write("[mock-ga4] %s\n" % args[0] % args[1:])

    def do_POST(self):
        length = int(self.headers.get("Content-Length", 0))
        body = json.loads(self.rfile.read(length).decode() or "{}")
        dims = [d.get("name") for d in body.get("dimensions", [])]
        if "pagePath" in dims:
            rows = [
                {"dimensionValues": [{"value": "/blog"}, {"value": "Blog"}],
                 "metricValues": [{"value": "123"}]},
                {"dimensionValues": [{"value": "/"}, {"value": "Home"}],
                 "metricValues": [{"value": "45"}]},
            ]
            resp = {
                "dimensionHeaders": [{"name": "pagePath"}, {"name": "pageTitle"}],
                "metricHeaders": [{"name": "screenPageViews", "type": "TYPE_INTEGER"}],
                "rows": rows,
                "rowCount": 2,
            }
        else:
            rows = [
                {"dimensionValues": [{"value": "20261201"}],
                 "metricValues": [{"value": "10"}, {"value": "25"}]},
                {"dimensionValues": [{"value": "20261202"}],
                 "metricValues": [{"value": "12"}, {"value": "30"}]},
            ]
            resp = {
                "dimensionHeaders": [{"name": "date"}],
                "metricHeaders": [
                    {"name": "activeUsers", "type": "TYPE_INTEGER"},
                    {"name": "screenPageViews", "type": "TYPE_INTEGER"},
                ],
                "rows": rows,
                "rowCount": 2,
            }
        data = json.dumps(resp).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 18082
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
