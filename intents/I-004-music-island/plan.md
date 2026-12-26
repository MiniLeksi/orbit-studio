---
intent: I-004
status: done
---
# Plan: music island

## Approach
The bar draws the song as a capsule. The panel is our own window, painted like the music card, and
opens and closes from the bar. Drawing and the open/close rules are kept apart from the window, so
they can be tested without a screen.

## Touches
- `src/top_bar.rs`, `src/app.rs`, `src/main.rs`, `src/media.rs`
- `src/island.rs` (new: the panel's picture and hit areas)
- `src/island_panel.rs` (new: the window, its growing and closing)

## Tasks
- [x] T-1: Capsule with song and artist, no buttons, highlighted under the mouse (covers R-1, R-2; test: centered, never over its neighbors, a click hits it)
- [x] T-2: Panel picture with cover, title, artist and buttons (covers R-3, R-7, R-8; test: each button is hit where it is drawn, nothing overlaps, disallowed looks off)
- [x] T-3: Panel grows out of the capsule, presses work, follows changes, closes (covers R-3, R-5, R-6, R-7; test: the open/close rules; live click test)
- [x] T-4: Progress line with times (covers R-4; test: counts on while playing, holds while paused, stays within the song, absent without a length)
- [x] T-5: Live test with the real mouse and film of the opening, install, docs, upload (covers all)

## Risks and rollback
- A click elsewhere is noticed by watching the mouse button, so a very short click could be missed; the live test covers it.
- The song position is only as good as what the playing app reports.
- Rollback: revert the commits; no stored data changes.

## Verification
`scripts/check.ps1`, then a live test. It pauses and resumes the music once and does not skip songs.
