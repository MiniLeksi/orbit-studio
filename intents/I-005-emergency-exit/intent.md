---
id: I-005
stage: intent
domains: [dock, tray, recovery]
status: accepted
author: owner
date: 2026-12-31
---
# Intent: emergency exit

## Problem
When the program ends without cleaning up, Windows stays half changed: the taskbar is transparent,
its icons sit in the middle, its clock is hidden, it may be auto-hidden, and an empty strip stays at
the top. This lasts until the program is opened again. A program that freezes or draws wrongly
cannot be got rid of without Task Manager.

## Proposed outcome
- After any crash, normal Windows is back by itself within a few seconds.
- One key combination closes Orbit Studio and brings normal Windows back, also when it is frozen.
- Success: ending the program by force, and pressing the keys while it is frozen, both leave an
  ordinary taskbar with its clock and no empty strip at the top.

## Affected users and systems
The taskbar take-over and restore from [I-001](../I-001-bar-dock-tray/intent.md).

## Constraints
- Light: the whole program stays under 40 MB, and whatever stands guard uses no processor time
  while it waits.
- No third-party packages, no internet, nothing injected into Explorer.
- Normal Exit and installing a new build work as before.

## Out of scope
- Crashes of Windows itself or of Explorer.
- Sending crash reports anywhere.

## Open questions
None. Start again once after a crash, and Ctrl+Alt+Shift+O, both accepted.
