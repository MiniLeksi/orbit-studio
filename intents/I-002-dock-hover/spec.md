---
intent: I-002
status: draft
---
# Spec: dock icons grow under the mouse

Stays a draft until the prototype has been tried with a real mouse.

## Requirements
- **R-1:** When the mouse is over a dock icon, Start, search or task view, that icon shall grow to 130% of its size, and shrink back when the mouse leaves.
- **R-2:** While an icon is enlarged, its badge shall grow along, and clicks, right-clicks, previews and drag and drop shall reach the real icon.
- **R-3:** When the dock slides away, is covered by a fullscreen app or by another window, no enlarged icon shall show.
- **R-4:** The tray menu shall offer a switch for the effect, under "Show".

## Design
- A click-through window above the taskbar shows the enlarged copy. Explorer itself is not changed.
- `PrintWindow` returns the taskbar as Explorer draws it, with real transparency, even while the dock is hidden. The copy is therefore the exact icon, badge included. The highlight behind the active app is calculated out of it.
- The small icon has to be covered where the large one doesn't reach. What lies behind it is calculated from one screen reading taken before the icon grows; under solid parts it is continued from the nearest see-through pixels.
- New pictures of the taskbar are taken on their own thread, so the movement never waits for Explorer.

## Prototype findings (2026-12-23, `prototypes/dock-hover`)
- One frame takes 0.6 ms (95% under 0.8 ms). Half of the frames come within 5.5 ms of each other and 95% within 11.2 ms.
- 4.6% of one core while icons grow without a pause. The cost while the mouse is away is not measured yet.
- Icons stay sharp at 130%, and see-through docks show no seam around them.
- Windows 10 refuses to hide a see-through window from screen readings, so the background cannot be read again while an icon is enlarged. A video behind a see-through dock would stand still in the few pixels under the small icon.

## Flagged concerns
1. The highlight that fades in under a real mouse was not tested yet, only a simulated visit.
2. Windows sends no event when the mouse reaches the dock. Asking about 30 times a second has to stay near 0% CPU.
