---
intent: I-003
status: approved
---
# Plan: desktop widgets

## Approach
One module owns the cards and their windows, one the files, and one small module per kind of card.
Everything that can be plain arithmetic or text handling is a function with unit tests; code that
talks to Windows stays thin. After each of T-3, T-4 and T-5 there is something the owner can use.

**Order of windows:** one rule, always "directly above the desktop". It is applied again whenever
another window comes to the front, an event the program already receives. That covers Win+D too.

**Picking a picture:** the Windows file dialog loads parts of Explorer and other programs into the
process that opens it, and they can stay in memory. So the program starts itself a second time for
the dialog and the scaling, and that copy ends right afterwards.

## Touches
- New: `src/widgets.rs` (cards and dragging), `src/card_window.rs` (their windows and order), `src/widget_store.rs` (files), `src/note.rs`, `src/picture.rs`, `src/music_card.rs`
- Changed: `src/app.rs`, `src/menu.rs`, `src/media.rs` (cover), `src/surface.rs`, `src/canvas.rs` (pictures with round corners), `src/main.rs` (second run for the file dialog), `Cargo.toml` (Windows' own picture decoder)

## Tasks
- [x] T-1: Files and places: the list of cards, note texts, safe swapping, keeping a card on the screen (covers R-3, R-5, R-16, R-14 partly; test: everything written reads back the same, damaged lines are skipped without losing other cards, an interrupted write leaves the old version, a card never ends up outside the free area at any size)
- [x] T-2: Card windows: directly above the desktop, also on Win+D and after an Explorer restart; dragging; the menu of a card (covers R-2, R-3, R-4, R-5, R-6; test: the order is right with an app in front, with the desktop shown and after returning; a drag ends where the mouse does)
- [x] T-3: Sticky note and the "Widgets" menu (covers R-1, R-6, R-7, R-13, R-14; test: typed text in several scripts is there after a restart, a failed save keeps the text and reports it, removing asks only when there is text)
- [x] T-4: Picture (covers R-1, R-10, R-11, R-12; test: every format, wide, tall and tiny pictures keep their proportions, a broken file adds no card, the original is unchanged, the card survives deleting the original)
- [x] T-5: Music card (covers R-1, R-7, R-8, R-9; test: with and without cover, song changes, nothing playing, buttons that aren't allowed, a cover above the limit)
- [ ] T-6: Measure, try out in the full program, write down what was found, `CHANGELOG.md` (covers R-15, R-16; test: memory and CPU with one card of each kind, idle and while music plays; no note text or file name in an error message). Measured and tested; open: the owner tries it.

## Risks and rollback
- Taking all cards away restores the program to how it is now: without cards no window, thread or file of this feature exists.
- Notes hold the owner's text. Tests use their own folder, never the real one, and removing the last card doesn't delete files of other cards.
- If the second run for the file dialog fails to start, the menu entry reports it and nothing else changes.
- Each task is its own commit, except T-1 to T-3: a card window needs something to show, and saving needs something to save.

## Verification
- `scripts/check.ps1` passes after every task.
- The owner tries it: typing, dragging, Win+D, a picture, music, a restart of the PC.
- Targets: under 40 MB with one card of each kind, near 0% CPU when nothing changes.
