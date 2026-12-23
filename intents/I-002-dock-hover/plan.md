---
intent: I-002
status: approved
---
# Plan: dock icons grow under the mouse

## Approach
Move the prototype's proven method into Orbit Studio as small modules. The picture arithmetic is
plain functions with unit tests; code that talks to Windows stays thin. The icon meter and the
reading thread share one way to find the icons, which asks Explorer once for all of them.

## Touches
- New: `src/dock_hover.rs` (state and movement), `src/magnifier.rs` (picture arithmetic), `src/dock_camera.rs` (reading thread), `src/overlay.rs` (the window above the taskbar)
- Changed: `src/icon_meter.rs`, `src/taskbar.rs`, `src/app.rs`, `src/parts.rs`, `src/surface.rs`, `Cargo.toml`

## Tasks
- [x] T-1: Picture arithmetic: take the highlight out, separate the icon, work out the background, enlarge (covers R-1 partly, R-2 partly, R-5; test: an icon put on a known background and highlight comes out exactly, scale 1 changes nothing, no pixel outside the button)
- [x] T-2: Growing and shrinking over time, one state per icon (covers R-1; test: reaches both ends, never overshoots, same result at 60 and 180 frames a second, ends with Windows' own highlight)
- [x] T-3: Reading thread, window order and the link to the dock: sliding, fullscreen, screenshot tools, icons that move, windows changing behind the dock (covers R-1, R-2, R-3, R-6; test: outdated pictures are refused; live sweep and a covering window like the prototype's)
- [x] T-4: Switch "Icon effect" in the menu, then measure (covers R-4, R-7; test: every switch combination, settings round trip; CPU and memory with the mouse away and on the dock)
- [x] T-5: Delete `prototypes/dock-hover`

## Risks and rollback
- The effect only paints above the taskbar. Switching it off or closing the program removes it completely.
- Each task is its own commit.

## Verification
- `scripts/check.ps1` passes after every task.
- The owner tries it on the real dock: sweeping, clicking, right-clicking, previews, dragging a file onto an icon, opening and closing apps, taking a screenshot.
- Targets: memory under 30 MB, no measurable CPU load with the mouse away, no visible stutter while moving.
