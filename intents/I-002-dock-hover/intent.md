---
id: I-002
stage: intent
domains: [dock, settings]
status: accepted
author: owner
date: 2026-12-23
---
# Intent: dock icons grow under the mouse

## Problem
The dock looks like a macOS dock but doesn't react to the mouse like one.

## Proposed outcome
The dock icon under the mouse grows a little, smoothly, and shrinks back when the mouse leaves.
Clicks, right-clicks, window previews and drag and drop keep working as before. A switch in the
tray menu turns the effect off.
Success: the effect looks smooth and sharp, and the program uses no extra CPU while the mouse is
away from the dock.

## Affected users and systems
The dock, which is the real Windows taskbar. Its icons are drawn by Explorer and cannot be resized
from outside, so an enlarged copy has to be drawn above the real icon and let clicks through.

## Constraints
- No code injected into Explorer, as in [I-001](../I-001-bar-dock-tray/intent.md).
- A throwaway prototype comes first: it has to show that the effect is smooth and that the real
  icon underneath doesn't show through. If it fails, the feature is dropped or changed.

## Out of scope
- Neighboring icons growing along in a wave.
- Bouncing icons when an app starts.

## Open questions
None.
