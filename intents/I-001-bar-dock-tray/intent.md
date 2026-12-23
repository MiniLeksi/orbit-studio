---
id: I-001
stage: spec
domains: [bar, dock, tray, settings]
status: accepted
author: owner
date: 2026-12-23
---
# Intent: top bar, floating dock and tray pill

## Problem
Centering and coloring the Windows 10 taskbar needs NiceTaskbar, a third-party app. A light
program of our own should take its place and give Windows a macOS-like top bar and dock.

## Proposed outcome
One program, started with Windows, that replaces NiceTaskbar completely and adds a top bar.
Success: NiceTaskbar can be uninstalled; memory stays under 30 MB and idle CPU near 0%
(targets, not yet measured); exiting always gives the normal taskbar back.

## Affected users and systems
The owner's PC: Windows 10 Pro 22H2 (19045), one monitor, taskbar at the bottom, large icons,
labels hidden. Explorer's taskbar windows are moved and styled from outside the process.

## Constraints
- No third-party apps and no internet access. Microsoft's Rust bindings for Windows are fine.
- No code injected into Explorer: a bug there would crash the taskbar.
- Light: no embedded browser.

## Out of scope
- Weather, in any form (owner's decision).
- For now: desktop cards, wallpaper-matched color, saved presets, multiple monitors, other languages.

## Open questions
None. Technical unknowns are listed in `spec.md` under Flagged concerns.
