# Intents

Each folder `I-NNN-<kebab>/` follows one change through the artifact chain:
`intent.md` (owner accepts) → `spec.md` (owner approves) → `plan.md` (owner approves) → PR.
Copy `docs/_templates/intent/` to start one. This table is the roadmap.
One agent owns an intent end to end (logic, UI, tests, CI/deploy it needs). Parallel work runs
across intents, one branch or worktree each, never across layers of the same intent.

| ID | Title | Domains | Stage | Status |
|---|---|---|---|---|
| [I-001](I-001-bar-dock-tray/intent.md) | Top bar, floating dock and tray pill | bar, dock, tray, settings | done | done |
| [I-002](I-002-dock-hover/intent.md) | Dock icons grow under the mouse | dock, settings | done | done |
| [I-003](I-003-desktop-widgets/intent.md) | Desktop widgets: music, picture, sticky note | widgets, settings | done | done |
| [I-004](I-004-music-island/intent.md) | Song in the bar opens a floating music panel | bar, media | done | done |
| [I-005](I-005-emergency-exit/intent.md) | Normal Windows comes back after a crash or on a key press | recovery, dock, tray | done | done |

<!-- Stage: intent | spec | plan | build | done. Status: draft | accepted | approved | in-progress | done | rejected -->

## Parked
<!-- Ideas not scheduled yet: one line each, with a date. Promote one by creating an intent. -->
- 2026-12-23: more desktop widgets: calendar, big clock, PC statistics
- 2026-12-23: color that matches the wallpaper
- 2026-12-23: saved style presets
