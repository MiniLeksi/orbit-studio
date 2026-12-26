---
intent: I-002
status: approved
---
# Spec: dock icons grow under the mouse

## Requirements
- **R-1:** When the mouse is over a dock icon, Start, search or task view, that icon shall grow to 130% of its size, and shrink back when the mouse leaves.
- **R-2:** While an icon is enlarged, its badge shall grow along, and clicks, right-clicks, previews and drag and drop shall reach the real icon.
- **R-3:** When the dock slides, is covered by a fullscreen app or by another window, no enlarged icon shall show.
- **R-4:** The tray menu shall offer a switch for the effect, under "Show".
- **R-5:** While an icon is enlarged, the light square Windows draws under the mouse shall not show. The active app shall stay marked.
- **R-6:** When icons move because an app opens or closes, the enlarged icon shall follow or shrink back at once.
- **R-8:** While a dock icon is dragged to another place, no enlarged icon shall show. A click alone, or a file dragged onto an icon, doesn't count as that.
- **R-9:** A taskbar preview and the desktop peek it starts shall not hide the bar, the dock or the tray, and no icon shall ever show twice.
- **R-7:** While the mouse is away from the dock, the effect shall add no measurable CPU load.

## Design
- A click-through window above the taskbar shows the enlarged copy. Explorer itself is not changed.
- `PrintWindow` returns the taskbar as Explorer draws it, with real transparency, even while the dock is hidden. The copy is therefore the exact icon, badge included. The highlight behind it is calculated out.
- The whole button under the mouse is painted over, not only the icon: Windows fades its square in and out, and any part of it left visible doesn't match our picture in time.
- What lies behind the button is calculated from a screen reading: exactly where the button is see-through, and continued from the nearest see-through pixels under solid parts.
- Pictures and screen readings are taken on their own thread for all icons that are not enlarged, so the movement never waits and never reads itself back.
- The reading thread checks the icons' places and whether another window covers the dock, before and after each reading. If anything differs, the reading is thrown away.
- When the dock slides, its icons move or something covers it, the enlarged icon disappears at once. It returns 60 ms after the last movement, or 300 ms after the dock is uncovered, because the pill needs that long to come back.
- What is behind the enlarged icon can change, for example when a click opens a window. Its new background is then the one last read, changed by as much as the pixels right beside the button changed, which our picture doesn't cover; only that change is blended across, so the pill's rounded end stays where it is. It counts once the icon is at full size and two readings agree.
- Only a background read while the button was uncovered when the picture was asked for is kept for the next visit: an estimate is wrong where the rounded end of the dock runs through the button.
- The effect has its own thread, which exists only while the effect is on and no app is fullscreen. Nothing else in the program waits for it.
- An icon counts as dragged once the mouse was pressed on it and moved as far as Windows itself asks for (4 pixels). The effect returns 300 ms after the button is released at the earliest, because Explorer still slides the icon into place for about 200 ms.
- Behind a button, the background is read wherever the taskbar is at least 40% see-through. The highlight of the active app under the mouse is half solid; with the earlier limit of 60% its whole background was guessed, which squared off the rounded end of the dock.
- All windows of the program are left out of Windows' peek, which otherwise hides them while the mouse is on a preview.
- After a visit to a preview Windows keeps the taskbar in front of our window while the preview stays open. The enlarged icon is then not shown, because it would only shimmer through the see-through taskbar behind the real one. It works again once the preview closes, a few seconds later.
- Buttons with a text label (taskbar set to never combine) are left alone: their icon isn't in the middle.
- Icons are recognized by their app, not by their place, so the highlight an icon had before the mouse came is still known after a move.
- Windows sometimes moves the taskbar in front of our window. The order is checked with every frame.

## Prototype findings (2026-12-23, prototype deleted afterwards)
- 130% is the right size.
- The first version showed ghosts, squares and flicker. The causes: our window stayed behind once the taskbar came to the front, the small cover didn't match the fading square, and every new icon waited for a screen reading. The current version showed none of these in a sweep over all icons with the real mouse pointer, also with the dock sliding in and the taskbar pushed to the front on purpose.
- The taskbar also came to the front by itself once while the mouse rested on an icon; the effect was back in front 5 ms later.
- Screenshot tools broke the earlier version: they cover the screen and can add a taskbar icon, which moves all others by half a place. Recreated with a test window, the current version stayed clean.
- One frame takes 1.0 ms (95% under 1.4 ms). Half of the frames come within 10 ms of each other and 95% within 12 ms.
- About 12% of one core while sweeping without a pause, about 1% of the whole processor here.
- Windows 10 refuses to hide a see-through window from screen readings. A video behind a see-through dock would therefore stand still behind the enlarged icon.

## Results (2026-12-23, real mouse pointer on the real dock, 180 Hz)
- Half of the frames come within 5.6 ms of each other and 95% within 6.0 ms, which is every screen refresh.
- One frame takes 1.0 ms. A sweep without a pause costs 18% of one core, 1.5% of the whole processor here, and about as much again in Explorer.
- Mouse away from the dock: 0 ms of CPU time in 12 seconds. The effect on its own used at most 5.2 MB.
- A white window opened behind the see-through dock shows a dark square around the enlarged icon for up to a quarter of a second, until the background is corrected.
- Left clicks reach the real icon: a test window reacted the same with and without the effect. A right-click opens the icon's menu.
- Fullscreen app: the effect stops within 16 ms and is back 0.2 s after the app closes.
- The switch in the menu stops and starts the effect at once and is remembered.
- The whole program with the effect: 21.7 MB, and 0 ms of CPU time in 10 seconds with the mouse away.
- In two of 21 runs with that white window the effect hid for a third of a second and came back by itself. The length fits the pause after another window covers an icon; which window is not known. It never happened while logging.
- The owner tried a real screenshot tool and dragging a file onto an icon in daily use: both looked normal.

- Found in daily use afterwards: while an icon was dragged to another place, it disappeared, was cut off, or left patches. The effect kept covering the old places while Explorer moved the icons. Filmed with the real mouse: the effect showed in 95 of 124 checks during a drag before R-8, and in 0 of 125 after it. It came back 0.3 to 0.4 seconds after the drop.

- Found in daily use afterwards, with a preview open: a box around the icon that did not match the dock's end, the dock's background disappearing while the mouse was on the preview, and a faint second icon afterwards. All three were filmed with the real mouse before the change and were gone after it.
- Found later: going back and forth between the last two icons could leave the end icon in a cut-out box with wallpaper above and below it. Seen in 11 of 40 rounds before the change; 0 of 40 after it, at both ends of the dock.
- Found next: over a moving wallpaper, resting on the end icon for a few seconds faded its top from the dock's color to the wallpaper's. Filmed before the change; after it the rounded end stayed whole through the same moves. A very faint difference in shade around the enlarged icon can still show while the wallpaper moves.

## Flagged concerns
1. Windows sends no event when the mouse reaches the dock, so its position has to be asked for (R-7).
2. Over something that moves behind the dock, the background of an enlarged icon is only approximated until the mouse leaves: what moved inside the button is not seen.
3. While an icon is enlarged its active mark stays as it was before the mouse came. After a click it only changes once the mouse leaves.
