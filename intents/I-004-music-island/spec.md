---
intent: I-004
status: approved
---
# Spec: music island

Replaces the buttons of [I-001](../I-001-bar-dock-tray/spec.md) R-10 in the top bar.

## Requirements
- **R-1:** While there is a song, the middle of the top bar shall show only its title and artist, in a rounded capsule, shortened when too long.
- **R-2:** While the mouse is on the capsule, it shall look highlighted.
- **R-3:** When the capsule is clicked, a panel shall grow out of it and float below it, with rounded corners, showing cover, title, artist, and previous, play/pause and next.
- **R-4:** Where the playing app reports them, the panel shall show how far the song is, as a line with the elapsed and total time.
- **R-5:** When the song or its state changes, the open panel shall follow.
- **R-6:** When the capsule is clicked again, somewhere else is clicked, the song ends or the bar hides, the panel shall close.
- **R-7:** The panel shall use the style, color and opacity of the bar, and shall not take the keyboard.
- **R-8:** Buttons the playing app doesn't allow shall look switched off; without a cover a note symbol shall show.

## Design
- **Capsule:** drawn by the top bar, a shade apart from it.
- **Panel:** our own window, drawn like the music card of [I-003](../I-003-desktop-widgets/spec.md), so corners are smooth and blur works. It grows from the capsule in about 0.2 seconds.
- **Closing on a click elsewhere:** while the panel is open the mouse button is looked at many times a second; the panel never becomes the active window.
- **Cover:** read by the existing listener while the Music part is on, so the panel opens with it.
- **Playback state and progress:** read only inside the app's change events and remembered; asking at any other moment can crash the program ([music](../../docs/how-to/troubleshooting/media.md)). This covers the bar and the music card of [I-003](../I-003-desktop-widgets/spec.md) too.

## Results
Tried with the real mouse on 2026-12-26, with a playing app: the panel opens from the capsule, pause and play work and the line stands still while paused, a second click, a click elsewhere and the calendar close it, a click on the panel does not, and the program in front keeps the keyboard. Memory 22 MB; 1.6% of one core while open. Looked at with the see-through and the blur style. Not tried live: previous and next, a song change while open, a fullscreen app.

## Flagged concerns
- How far a song is comes from the playing app and is updated only now and then; in between it is counted on by the clock. Some apps report nothing, and then the line is left out. The owner's player was seen to report position and length, refreshed every few seconds.

## Decisions
- The cover is shown as the app sends it, including any logo in the picture: trimming it would depend on one app keeping its layout.

## Open questions carried from intent.md
None. The progress line stays (R-4).
