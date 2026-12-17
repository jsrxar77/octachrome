# Octachrome

- **To continue the work, read `docs/architecture.md` first** (what Octachrome is, how it is built, decisions taken, how to build, run and test), then `docs/roadmap.md` (status and next steps).
- The product owner, Javi, writes in Rioplatense Spanish: **answer him in that language.** Everything in the repository (code, comments, documents) is in English.
- `docs/` holds exactly six documents: `architecture.md`, `design.md`, `buttons.md`, `instruments.md`, `features.md` and `roadmap.md`. Do not add a seventh. Keep them current with the `octachrome-docs` skill (`.claude/skills/octachrome-docs/`).
- Everything seen on screen or handled with the MK3 follows `docs/design.md` (UX/UI treatise). Read it before touching `crates/octachrome-ui`, `crates/octachrome/src/controller.rs` or `twin/octachrome-twin.html`.
- A UI change is tried first in `twin/octachrome-twin.html`, and `docs/design.md` is updated in the same PR.
- **Javi's clone stays on `main`** (`/Volumes/Storage/Projects/apps/octachrome`, which the `octachrome` command builds and plays): Claude works in a worktree of its own (`git worktree add <scratch> -b <branch> origin/main`) and never leaves that clone on another branch, or the MK3 plays old code (2026-12-17).
- **Up to date means published (Javi, 2026-12-17).** A change is finished only when the code, the six documents, the manual (`guide/manual.tpl.html`), the panel (`guide/mk3.js`), the twin and `CHANGELOG.md` agree, it is merged to `main` in the same turn (one PR per change, never stacked), and the live site (https://jsrxar77.github.io/octachrome/) shows it. The Stop hook (`.claude/hooks/docs-check.sh`) stops Claude while work is outside `main` or the live `mk3.js` differs from `main`'s.
- What each button does: `docs/buttons.md`. What the system must do and how each behaviour is tested: `docs/features.md`.
- No GPL dependencies and no GPL code (Encdr, autotel/maschine-mk3-linux and Deckard are GPL): the MK3 protocol is implemented separately, from facts only.
- Instruments are the centre of the product: follow `docs/instruments.md` (at most 8 parameters, a drawing that explains the sound).
- Mutable Instruments code (STM32, MIT) can be used, but without its module names. Surge XT and Vital are GPL: do not include without a decision from Javi.
- The brand mark is eight buttons in the order red, orange, yellow, green, blue, indigo, violet, white, laid out as the MK3 lays out eight (group keys 4 + 4, or eight knobs in a row): `docs/design.md` §2.3, colours per theme in `Theme.brand`. **Every picture of the unit follows the real front panel** (`guide/mk3.js`, §2.4). Respect both, always.
- Eight and eight: 8 factory + 8 user instruments, 8 factory + 8 user projects (`docs/instruments.md` §7).
- **Button lights: a button is lit if and only if it has a function in the current context; a toggle goes strong when pressed and faint when pressed again (KEYBOARD, CHORDS).** A new function brings its light in the same change: `lights::all()`, `lights::light`, `F-L09`, the twin (`docs/design.md` §2.6).
- Both MK3 screens animate. Never assume either one is still.
