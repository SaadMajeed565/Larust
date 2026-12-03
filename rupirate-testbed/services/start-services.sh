#!/usr/bin/env bash
# Start all testbed support services (localhost only, fake credentials).
# Usage: ./start-services.sh [start|stop|status]
#   start  — launch Meilisearch + mock OAuth/Mailcoach/GA4/Ray servers
#   stop   — kill them
#   status — show which are listening
set -u
DIR="$(cd "$(dirname "$0")" && pwd)"
PIDDIR="$DIR/.pids"
mkdir -p "$PIDDIR"

start_one() {
    local name="$1"; shift
    local port="$1"; shift
    if (command -v ss >/dev/null && ss -ltn 2>/dev/null | grep -q ":$port ") || \
       (command -v nc >/dev/null && nc -z 127.0.0.1 "$port" 2>/dev/null); then
        echo "$name already listening on $port"
        return 0
    fi
    nohup "$@" > "$DIR/$name.log" 2>&1 &
    echo $! > "$PIDDIR/$name.pid"
    echo "started $name (pid $!, port $port)"
}

stop_one() {
    local name="$1"
    if [ -f "$PIDDIR/$name.pid" ]; then
        kill "$(cat "$PIDDIR/$name.pid")" 2>/dev/null || true
        rm -f "$PIDDIR/$name.pid"
        echo "stopped $name"
    fi
}

case "${1:-start}" in
    start)
        start_one meilisearch 7700 "$DIR/meilisearch" --db-path "$DIR/meili-data" --http-addr 127.0.0.1:7700
        start_one mock-oauth 18080 python3 "$DIR/mock-oauth.py" 18080
        start_one mock-mailcoach 18081 python3 "$DIR/mock-mailcoach.py" 18081
        start_one mock-ga4 18082 python3 "$DIR/mock-ga4.py" 18082
        start_one mock-ray 23517 python3 "$DIR/mock-ray.py"
        sleep 1
        echo "---"
        "$0" status
        ;;
    stop)
        for n in meilisearch mock-oauth mock-mailcoach mock-ga4 mock-ray; do stop_one "$n"; done
        ;;
    status)
        for spec in "meilisearch 7700" "mock-oauth 18080" "mock-mailcoach 18081" "mock-ga4 18082"; do
            set -- $spec
            if nc -z 127.0.0.1 "$2" 2>/dev/null; then echo "$1: UP on 127.0.0.1:$2"; else echo "$1: DOWN (127.0.0.1:$2)"; fi
        done
        if [ -f "$PIDDIR/mock-ray.pid" ] && kill -0 "$(cat "$PIDDIR/mock-ray.pid")" 2>/dev/null; then
            echo "mock-ray: UP (HTTP 127.0.0.1:23517)"
        else
            echo "mock-ray: DOWN (HTTP 127.0.0.1:23517)"
        fi
        ;;
    *)
        echo "usage: $0 [start|stop|status]" >&2; exit 1 ;;
esac
