#!/usr/bin/env bash
# Exercise the testbed end to end and record results.
# Usage: ./exercise.sh [base-url]
# Requires: app running on $BASE (default http://127.0.0.1:8000),
# services started (services/start-services.sh start), DB seeded.
# Writes results to exercise-results.log in this directory.
set -u
BASE="${1:-http://127.0.0.1:8000}"
LOG="$(cd "$(dirname "$0")" && pwd)/exercise-results.log"
: > "$LOG"
PASS=0; FAIL=0; SKIP=0

skip() { # skip <name> <reason>
    echo "SKIP $1 -- $2" | tee -a "$LOG"; SKIP=$((SKIP+1))
}

check() { # check <name> <expected-status> <url> [curl-args...]
    local name="$1" want="$2" url="$3"; shift 3
    local code
    code=$(curl -s -o /tmp/exercise-body.txt -w "%{http_code}" "$@" "$url" 2>/dev/null || echo "000")
    if [ "$code" = "$want" ]; then
        echo "PASS $name ($code) $url" | tee -a "$LOG"; PASS=$((PASS+1))
    else
        echo "FAIL $name (want $want got $code) $url -- $(head -c 200 /tmp/exercise-body.txt)" | tee -a "$LOG"; FAIL=$((FAIL+1))
    fi
}

check_body() { # check_body <name> <needle> <url> [curl-args...]
    local name="$1" needle="$2" url="$3"; shift 3
    curl -s "$@" "$url" -o /tmp/exercise-body.txt 2>/dev/null
    if grep -qF "$needle" /tmp/exercise-body.txt; then
        echo "PASS $name (contains '$needle') $url" | tee -a "$LOG"; PASS=$((PASS+1))
    else
        echo "FAIL $name (missing '$needle') $url -- $(head -c 200 /tmp/exercise-body.txt)" | tee -a "$LOG"; FAIL=$((FAIL+1))
    fi
}

echo "== health / framework ==" | tee -a "$LOG"
check "up" 200 "$BASE/up"
check "welcome" 200 "$BASE/"
check "version" 200 "$BASE/api/version"

echo "== blog (markdown, schema-org, translatable) ==" | tee -a "$LOG"
check "blog index" 200 "$BASE/blog"
check_body "blog has post" "Post number" "$BASE/blog"
check "blog show" 200 "$BASE/blog/seed-post-1"
check_body "blog show json-ld" "application/ld+json" "$BASE/blog/seed-post-1"
check "blog 404" 404 "$BASE/blog/no-such-post"

echo "== package routes ==" | tee -a "$LOG"
check "inspire" 200 "$BASE/inspire"
check "health" 200 "$BASE/health"
check "feed rss" 200 "$BASE/feed/blog"
check "sitemap" 200 "$BASE/sitemap.xml"
check "site-search" 200 "$BASE/search?q=rust"
check "schedule-monitor" 200 "$BASE/schedule-monitor"
check "robots" 200 "$BASE/robots.txt"
check_body "robots disallows admin" "Disallow: /admin" "$BASE/robots.txt"
check "old-blog redirect" 301 "$BASE/old-blog"

echo "== api (query-builder, data, scout, settings, translatable) ==" | tee -a "$LOG"
check "api posts" 200 "$BASE/api/posts"
check_body "api posts filter" "seed-post" "$BASE/api/posts?filter[title]=seed-post-1"
check "api post show" 200 "$BASE/api/posts/1"
check "api search" 200 "$BASE/api/search?q=rust"
check_body "api search (scout)" "keys" "$BASE/api/search?q=quick%20brown%20fox"
check "api translated" 200 "$BASE/api/translated-posts"
check "api settings" 200 "$BASE/api/settings/site.name"
check_body "site-search finds posts" "seed-post" "$BASE/search?q=quick%20brown%20fox"
check "api data-demo" 200 "$BASE/api/data-demo" -X POST -H 'Content-Type: application/json' -d '{"title":"Hello","body":"World"}'
check "api data-demo invalid" 422 "$BASE/api/data-demo" -X POST -H 'Content-Type: application/json' -d '{"title":"","body":""}'

echo "== auth (login, sanctum, passport) ==" | tee -a "$LOG"
# Login as the seeded admin: fetch the form first (CSRF token + session cookie),
# then POST email/password/_token with the cookies.
curl -s -c /tmp/exercise-cookies.txt "$BASE/login" -o /tmp/exercise-login.html
TOKEN=$(grep -o 'name="_token" value="[^"]*"' /tmp/exercise-login.html | head -1 | sed 's/.*value="//; s/"$//')
curl -s -c /tmp/exercise-cookies.txt -b /tmp/exercise-cookies.txt \
    -X POST "$BASE/login" -d "email=admin@testbed.local&password=password&_token=$TOKEN" \
    -o /tmp/exercise-body.txt -w "login: %{http_code}\n" | tee -a "$LOG"
check "dashboard (authed)" 200 "$BASE/dashboard" -b /tmp/exercise-cookies.txt
check "dashboard (guest)" 401 "$BASE/dashboard"
check "api me (no token)" 401 "$BASE/api/me"
check "api passport-me (no token)" 401 "$BASE/api/passport-me"
# Sanctum: create a token with the session, then use it as a bearer token.
curl -s -b /tmp/exercise-cookies.txt "$BASE/uploads/new" -o /tmp/exercise-upload.html
CTOKEN=$(grep -o 'name="_token" value="[^"]*"' /tmp/exercise-upload.html | head -1 | sed 's/.*value="//; s/"$//')
TOKEN=$(curl -s -b /tmp/exercise-cookies.txt -X POST "$BASE/tokens" -d "_token=$CTOKEN" | python3 -c "import json,sys; print(json.load(sys.stdin)['token'])" 2>/dev/null)
check_body "api me (sanctum token)" "admin@testbed.local" "$BASE/api/me" -H "Authorization: Bearer $TOKEN"
check "mailcoach lists (authed)" 200 "$BASE/admin/mailcoach" -b /tmp/exercise-cookies.txt
check_body "mailcoach lists content" "Testbed List" "$BASE/admin/mailcoach" -b /tmp/exercise-cookies.txt

echo "== exports / tools ==" | tee -a "$LOG"
check "xlsx export" 200 "$BASE/exports/users.xlsx" -b /tmp/exercise-cookies.txt
check "csv export" 200 "$BASE/exports/users.csv" -b /tmp/exercise-cookies.txt
check "ods export" 200 "$BASE/exports/users.ods" -b /tmp/exercise-cookies.txt
check "xlsx export (guest)" 401 "$BASE/exports/users.xlsx"
check "csv export (guest)" 401 "$BASE/exports/users.csv"
check "ods export (guest)" 401 "$BASE/exports/users.ods"
check "simple csv" 200 "$BASE/exports/simple.csv"
check "pdf text" 200 "$BASE/exports/pdf-text"
check "tools page" 200 "$BASE/tools"
check "db dump" 200 "$BASE/tools/dump"
if command -v pg_dump >/dev/null 2>&1; then
    check "pg dump" 200 "$BASE/tools/dump-pg"
else
    skip "pg dump" "pg_dump not installed"
fi
if command -v mysqldump >/dev/null 2>&1; then
    check "mysql dump" 200 "$BASE/tools/dump-mysql"
else
    skip "mysql dump" "mysqldump not installed"
fi
# Public-host TLS is NOT TESTED here: the proxy blocks external TLS handshakes
# and the crate verifies strictly against webpki roots (self-signed fails too).
# The parsing path is exercised against the local self-signed cert instead.
check "ssl local cert" 200 "$BASE/tools/ssl-local"
check_body "ssl local matches localhost" "true" "$BASE/tools/ssl-local"
if command -v google-chrome >/dev/null 2>&1 || command -v chromium >/dev/null 2>&1; then
    check_body "screenshot" '"ok":true' "$BASE/tools/screenshot"
else
    check_body "screenshot (no chrome)" "chrome binary not found" "$BASE/tools/screenshot"
fi
check_body "chrome pdf (no chrome)" "headless browser not found" "$BASE/tools/pdf"
check_body "lighthouse (no lighthouse)" "lighthouse binary not found" "$BASE/tools/lighthouse"
check "contact form" 200 "$BASE/contact"
check "tenant (no header)" 200 "$BASE/tenant"

echo "== billing ==" | tee -a "$LOG"
check "invoices (authed)" 200 "$BASE/billing/invoices" -b /tmp/exercise-cookies.txt
INVOICE_PATH=$(curl -s -b /tmp/exercise-cookies.txt "$BASE/billing/invoices" | grep -o '/billing/invoices/[0-9]*/pdf' | head -1)
check "invoice pdf" 200 "$BASE$INVOICE_PATH" -b /tmp/exercise-cookies.txt
check "subscription" 200 "$BASE/billing/subscription" -b /tmp/exercise-cookies.txt
# Checkout POST needs a fresh CSRF token (rotates on login): take it from an
# authed form page.
curl -s -b /tmp/exercise-cookies.txt "$BASE/uploads/new" -o /tmp/exercise-upload.html
CTOKEN=$(grep -o 'name="_token" value="[^"]*"' /tmp/exercise-upload.html | head -1 | sed 's/.*value="//; s/"$//')
check "checkout (no stripe key)" 200 "$BASE/billing/checkout" -X POST -b /tmp/exercise-cookies.txt -d "_token=$CTOKEN"

echo "== uploads ==" | tee -a "$LOG"
check "upload form" 200 "$BASE/uploads/new" -b /tmp/exercise-cookies.txt
check "media list" 200 "$BASE/uploads" -b /tmp/exercise-cookies.txt

echo "== socialite / oauth ==" | tee -a "$LOG"
check "socialite facebook redirect" 302 "$BASE/auth/facebook"
check "framework mock redirect" 302 "$BASE/login/mock/redirect"

echo "" | tee -a "$LOG"
echo "RESULT: $PASS passed, $FAIL failed, $SKIP skipped" | tee -a "$LOG"
