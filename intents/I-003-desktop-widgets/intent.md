---
id: I-003
stage: intent
domains: [widgets, settings]
status: accepted
author: owner
date: 2026-12-23
---
# Intent: desktop widgets

## Problem
The wallpaper area shows nothing but icons. Useful and personal things should have a place there,
as on a customized Mac.

## Proposed outcome
Rounded cards on the desktop, behind all windows, in the same style as the top bar and dock:
- **Music:** cover picture, song, artist, and previous, play/pause and next.
- **Picture:** shows an image file the user picks.
- **Sticky note:** text typed right on the card and saved by itself.

Cards can be dragged anywhere, keep their place, and are added and removed from the tray menu.
There can be several notes and pictures.
Success: with one card of each kind the program stays under 40 MB of memory and near 0% CPU when idle.

## Affected users and systems
The desktop and its icons, and the music listener from [I-001](../I-001-bar-dock-tray/intent.md).

## Constraints
- Light: a picture is scaled down once to the size of its card, and only that small copy stays in memory.
- Private: notes and pictures stay on the PC, outside the project folder, and are never uploaded.
- No embedded browser, no internet access, no third-party packages.

## Out of scope
- Weather, in any form.
- For now: calendar, big clock and PC statistics cards, animated pictures, formatted text in notes.

## Open questions
None.
