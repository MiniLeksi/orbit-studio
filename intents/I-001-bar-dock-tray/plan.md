---
intent: I-001
status: approved
---
# Plan: top bar, floating dock and tray pill

## Approach
One Rust program using Microsoft's `windows` crate. Each task ends in something the owner can run.
Stage 1 replaces NiceTaskbar; stage 2 adds the top bar. The app reacts to window events and only
polls where Windows offers no event. Layout, color and settings logic are plain functions with
unit tests; code that talks to Windows stays in thin modules. The prototype is a reference, not a base.

## Touches
- `Cargo.toml`, `build.rs`, `src/`, `scripts/check.ps1`, `scripts/install.ps1`

## Tasks
### Stage 1: replaces NiceTaskbar
- [x] T-1: App skeleton: single instance, tray icon with Exit, restore on exit and on start after a crash, `scripts/check.ps1` running format, lint, test and build (covers R-11 partly, R-12; test: restore state survives a killed process)
- [x] T-2: Dock and tray pill with smooth corners, event-driven, surviving an Explorer restart, Windows clock hidden (covers R-4, R-5; test: layout for 0, 1 and many icons and at 100-150% scaling)
- [x] T-3: "Hide the dock" / "Keep the dock visible", hidden in true fullscreen, settings saved (covers R-3 partly, R-6, R-7, R-8; test: window state to dock state table, settings round trip and damaged file)
- [x] T-4: Styles, palette, custom and recent colors, opacity; blur with smooth corners is tried first (covers R-9; test: color conversion and recent-color order)
- [x] T-5: "Start with Windows" (covers R-11 partly; test: startup entry is added and removed)

### Stage 2: top bar
- [x] T-6: Top bar with app name, date and clock; reserves its space, hides in fullscreen (covers R-1 partly, R-2, R-3; test: bar layout and clock text)
- [x] T-7: CPU and memory (covers R-1 partly; test: usage calculation from two samples)
- [x] T-8: Music with previous, play/pause and next (covers R-1 partly, R-10; test: shown and hidden states)
- [x] T-9: On/off switch for each part, then a one-hour measurement run (covers R-11; test: every switch combination gives a valid layout)

### Found in the full-day trial
- [x] T-10: Move windows out from under the top bar (covers R-13; test: remembered split, fixed size, second screen, no endless tries)

## Risks and rollback
- The taskbar is left in an odd state: Exit, reopening the app or restarting Explorer restores it. T-1 comes first for this reason.
- Blur conflicts with smooth corners: see concern 1 in `spec.md`.
- Every task is its own commit, so each can be undone separately.

## Verification
- `scripts/check.ps1` passes after every task.
- The owner tries each task on the real taskbar.
- Before NiceTaskbar is uninstalled: a full day of use, including a restart of the PC and one of Explorer.
- Targets: under 30 MB of memory and under 0.1% CPU when idle.

## One-hour measurement (2026-12-23, all parts on, one reading a minute)
| | Result | Target |
|---|---|---|
| Memory (working set) | 18.8 to 19.5 MB | under 30 MB: met |
| CPU, share of the whole processor (Task Manager's scale, 12 logical cores) | 0.016% on average | under 0.1%: met |
| CPU, share of one core | 0.197% on average, 0.443% in the busiest minute | the target named no scale; on this one it would be missed |

- Handles (248 to 259), GDI objects (9) and threads (7 to 10) did not climb.
- Memory moved between a low level (18.9 to 19.0 MB) and a high one (19.3 to 19.5 MB). It was at the high one more often in the second half, but still dropped back to 19.0 MB in minute 57. That is no sign of a leak, but one hour cannot rule out a very slow one: compare memory again after the full-day trial.
- What else the PC was doing was not recorded, so this is ordinary running and not a strictly idle PC.
- The program closed normally, and the taskbar and work area were as before.
