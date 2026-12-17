#!/bin/bash
# Stop hook (Claude Code): before Claude ends a turn, the documents must follow the code.
# - If code that changes behaviour (crates/, twin/) differs from origin/main but none of the six documents in docs/ does,
#   Claude is stopped once and asked to update them with the octachrome-docs skill (or to say why nothing changes).
# - If docs/buttons.md, guide/ or twin/ changed, the site is built and checked (scripts/check-site.py: links, and the
#   status of every button in guide/mk3.js against docs/buttons.md, which is where the manual takes its list from).
# It never loops: when Claude has already been stopped once in this turn (stop_hook_active), it lets it end.
set -u
input=$(cat)
[ "$(printf '%s' "$input" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("stop_hook_active", False))' 2>/dev/null)" = "True" ] && exit 0
root=$(git rev-parse --show-toplevel 2>/dev/null) || exit 0
cd "$root" || exit 0
base=$(git merge-base HEAD origin/main 2>/dev/null) || exit 0
changed=$( { git diff --name-only "$base"; git ls-files --others --exclude-standard; } | sort -u)
[ -z "$changed" ] && exit 0

reasons=()
if printf '%s\n' "$changed" | grep -qE '^(crates/|twin/)' && ! printf '%s\n' "$changed" | grep -qE '^docs/(architecture|design|buttons|instruments|features|roadmap)\.md$'; then
  files=$(printf '%s\n' "$changed" | grep -E '^(crates/|twin/)' | head -8 | tr '\n' ' ')
  reasons+=("Code changed ($files) but none of the six documents in docs/ did. Use the octachrome-docs skill: update buttons.md (status ✓/◐/○ as the code does it), features.md, roadmap.md and whatever else the change touches, and guide/manual.tpl.html and guide/mk3.js if what a button does or its status changed. If the change truly alters nothing that is documented (a refactor, a comment), say so to Javi in one line.")
fi
if printf '%s\n' "$changed" | grep -qE '^(docs/buttons\.md|guide/|twin/|scripts/(build|check)-site\.py)'; then
  if ! out=$(python3 scripts/build-site.py 2>&1 >/dev/null && python3 scripts/check-site.py 2>&1); then
    reasons+=("The site check fails (the manual and the home page are built from docs/buttons.md and guide/): $(printf '%s\n' "$out" | grep -E 'FAIL|Error' | head -8 | tr '\n' ' ')")
  fi
fi
[ ${#reasons[@]} -eq 0 ] && exit 0
python3 -c 'import json,sys; print(json.dumps({"decision": "block", "reason": " ".join(sys.argv[1:])}))' "${reasons[@]}"
