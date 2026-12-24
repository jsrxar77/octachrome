#!/bin/bash
# Stop hook (Claude Code): before Claude ends a turn, the documents must follow the code.
# - If code that changes behaviour (crates/, twin/) differs from origin/main but none of the six documents in docs/ does,
#   Claude is stopped once and asked to update them with the octachrome-docs skill (or to say why nothing changes).
# - If docs/buttons.md, guide/ or twin/ changed, the site is built and checked (scripts/check-site.py: links, and the
#   status of every button in guide/mk3.js against docs/buttons.md, which is where the manual takes its list from).
# - "Up to date" means published (the owner, 2026-12-17): work that is not in origin/main yet (commits ahead of it, or uncommitted
#   changes to code, docs, guide or twin), or a live site (GitHub Pages) whose guide/mk3.js is not the one on main, stops Claude
#   until it is merged and the live page is checked.
# It never loops: when Claude has already been stopped once in this turn (stop_hook_active), it lets it end.
set -u
input=$(cat)
[ "$(printf '%s' "$input" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("stop_hook_active", False))' 2>/dev/null)" = "True" ] && exit 0
root=$(git rev-parse --show-toplevel 2>/dev/null) || exit 0
cd "$root" || exit 0
timeout 10 git fetch -q origin main 2>/dev/null
base=$(git merge-base HEAD origin/main 2>/dev/null) || exit 0
changed=$( { git diff --name-only "$base"; git ls-files --others --exclude-standard; } | sort -u)

reasons=()
if printf '%s\n' "$changed" | grep -qE '^(crates/|twin/)' && ! printf '%s\n' "$changed" | grep -qE '^docs/(architecture|design|buttons|instruments|features|roadmap)\.md$'; then
  files=$(printf '%s\n' "$changed" | grep -E '^(crates/|twin/)' | head -8 | tr '\n' ' ')
  reasons+=("Code changed ($files) but none of the six documents in docs/ did. Use the octachrome-docs skill: update buttons.md (status ✓/◐/○ as the code does it), features.md, roadmap.md and whatever else the change touches, and guide/manual.tpl.html and guide/mk3.js if what a button does or its status changed. If the change truly alters nothing that is documented (a refactor, a comment), say so to the owner in one line.")
fi
if printf '%s\n' "$changed" | grep -qE '^(docs/buttons\.md|guide/|twin/|scripts/(build|check)-site\.py)'; then
  if ! out=$(python3 scripts/build-site.py 2>&1 >/dev/null && python3 scripts/check-site.py 2>&1); then
    reasons+=("The site check fails (the manual and the home page are built from docs/buttons.md and guide/): $(printf '%s\n' "$out" | grep -E 'FAIL|Error' | head -8 | tr '\n' ' ')")
  fi
fi
# published: nothing of the work left outside main
ahead=$(git rev-list --count origin/main..HEAD 2>/dev/null || echo 0)
dirty=$( { git diff --name-only HEAD; git ls-files --others --exclude-standard; } 2>/dev/null | grep -E '^(crates/|docs/|guide/|twin/|scripts/|CHANGELOG\.md|README\.md)' | head -5 | tr '\n' ' ')
if [ "$ahead" -gt 0 ] || [ -n "$dirty" ]; then
  reasons+=("Not published: $ahead commit(s) of $(git branch --show-current) are not in origin/main${dirty:+, and these are not committed: $dirty}. Up to date means merged to main and the live site checked: commit, open the PR, merge it (gh pr merge), then check https://jsrxar77.github.io/octachrome/ once the Pages workflow has run. If this work belongs to another session, say so to the owner in one line.")
fi
# published: the live site is what main has
if live=$(curl -fsS --max-time 8 https://jsrxar77.github.io/octachrome/mk3.js 2>/dev/null) && want=$(git show origin/main:guide/mk3.js 2>/dev/null); then
  if [ "$live" != "$want" ]; then
    reasons+=("The live site is not what main has yet (guide/mk3.js differs from https://jsrxar77.github.io/octachrome/mk3.js). Check the Pages workflow (gh run list --workflow pages.yml --limit 3), wait for it or fix it, and check the live page again before saying it is done.")
  fi
fi
[ ${#reasons[@]} -eq 0 ] && exit 0
python3 -c 'import json,sys; print(json.dumps({"decision": "block", "reason": " ".join(sys.argv[1:])}))' "${reasons[@]}"
