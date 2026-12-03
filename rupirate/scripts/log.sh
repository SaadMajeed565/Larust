#!/bin/bash
# Append one line to BUILD-LOG.md, serialized via flock.
# Usage: log.sh "rupirate-settings | DONE | 12 passed, 0 failed | notes"
set -euo pipefail
ROOT="$HOME/workspace/rupirate"
LOCK="$ROOT/.build.lock"
exec 9>"$LOCK"
flock 9
printf '%s\n' "$1" >> "$ROOT/BUILD-LOG.md"
echo "logged: $1"
