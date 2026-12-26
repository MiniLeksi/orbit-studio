---
id: I-004
stage: intent
domains: [bar, media]
status: accepted
author: owner
date: 2026-12-26
---
# Intent: music island

## Problem
The song in the top bar comes with three small buttons, which makes the middle of the bar busy, and
the bar is too low to show the cover.

## Proposed outcome
The bar shows only the song and artist. A click on them opens a floating rounded panel with the
cover and the playback buttons, in the manner of the island on an iPhone.
Success: the panel opens within a quarter of a second, and the program stays under 40 MB.

## Affected users and systems
The top bar and the music listener from [I-001](../I-001-bar-dock-tray/intent.md).

## Constraints
- Light, no third-party packages, no internet.
- Opening the panel must not take the keyboard from the program in use.

## Out of scope
- Volume, lists of songs, choosing between playing apps.
- Jumping to a place in the song.

## Open questions
None.
