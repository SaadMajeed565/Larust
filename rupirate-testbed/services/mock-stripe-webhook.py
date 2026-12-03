#!/usr/bin/env python3
"""Send a fake Stripe webhook event to the testbed (FAKE signing secret only).

Usage:
  python3 mock-stripe-webhook.py [event-type] [app-url]
  e.g. python3 mock-stripe-webhook.py invoice.paid http://127.0.0.1:8000

Signs with the test secret whsec_testbed123 so the cashier webhook route
can verify it exactly like a real Stripe signature.
"""
import hashlib
import hmac
import json
import sys
import time
import urllib.request

SECRET = "whsec_testbed123"
EVENTS = {
    "invoice.paid": {
        "id": "in_test123",
        "object": "invoice",
        "customer": "cus_test123",
        "status": "paid",
        "amount_paid": 4200,
        "currency": "usd",
    },
    "customer.subscription.deleted": {
        "id": "sub_test123",
        "object": "subscription",
        "customer": "cus_test123",
        "status": "canceled",
    },
    "customer.created": {
        "id": "cus_test123",
        "object": "customer",
        "email": "mock@testbed.local",
    },
}


def main():
    event_type = sys.argv[1] if len(sys.argv) > 1 else "invoice.paid"
    base = sys.argv[2] if len(sys.argv) > 2 else "http://127.0.0.1:8000"
    obj = EVENTS.get(event_type, {"id": "evt_test", "object": "unknown"})
    payload = json.dumps({
        "id": "evt_test123",
        "object": "event",
        "type": event_type,
        "data": {"object": obj},
    }, separators=(",", ":")).encode()
    ts = str(int(time.time()))
    signed = f"{ts}.{payload.decode()}"
    sig = hmac.new(SECRET.encode(), signed.encode(), hashlib.sha256).hexdigest()
    req = urllib.request.Request(
        f"{base}/stripe/webhook",
        data=payload,
        headers={
            "Content-Type": "application/json",
            "Stripe-Signature": f"t={ts},v1={sig}",
        },
        method="POST",
    )
    with urllib.request.urlopen(req) as resp:
        print(resp.status, resp.read().decode()[:500])


if __name__ == "__main__":
    main()
