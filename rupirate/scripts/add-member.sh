#!/bin/bash
# Add a member to the workspace Cargo.toml, serialized via flock.
# Usage: add-member.sh rupirate-settings
set -euo pipefail
MEMBER="$1"
ROOT="$HOME/workspace/rupirate"
LOCK="$ROOT/.build.lock"
exec 9>"$LOCK"
flock 9
python3 - "$ROOT/Cargo.toml" "$MEMBER" <<'PY'
import re, sys
path, member = sys.argv[1], sys.argv[2]
text = open(path).read()
if f'"{member}"' in text:
    print(f"member {member} already present")
    sys.exit(0)
m = re.search(r'(members\s*=\s*\[)(.*?)(\])', text, re.S)
if not m:
    print("ERROR: members list not found in Cargo.toml", file=sys.stderr)
    sys.exit(1)
inner = m.group(2)
if not inner.endswith("\n"):
    inner += "\n"
new = m.group(1) + inner + f'    "{member}",\n' + m.group(3)
open(path, "w").write(text[:m.start()] + new + text[m.end():])
print(f"added member {member}")
PY
