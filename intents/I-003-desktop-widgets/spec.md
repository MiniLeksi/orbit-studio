---
intent: I-003
status: approved
---
# Spec: desktop widgets

## Requirements
### All cards
- **R-1:** The tray menu shall have a "Widgets" submenu: "Music" (on or off), "Add picture..." and "Add note". All start switched off.
- **R-2:** The cards shall stay behind all app windows and above the desktop icons, and shall not appear in the taskbar or in Alt+Tab.
- **R-3:** When the owner drags a card, it shall follow the mouse, stay fully on the screen between the top bar and the dock, and be in the same place after a restart.
- **R-4:** When the desktop is shown (Win+D), the cards shall stay visible.
- **R-5:** When the screen size or scaling changes, each card shall move back onto the screen if it would be outside.
- **R-6:** When a card is right-clicked, a menu shall offer what applies to it, always including "Remove". Removing a note that contains text shall ask first.
- **R-7:** The music card shall use the color and opacity chosen for the bar and dock; a picture fills its card; a note has the chosen color without the opacity, with light or dark text, whichever reads better on it. A new choice shows at once.

### Music
- **R-8:** The card shall show cover, title, artist, and previous, play/pause and next, for the same song as the top bar. Without a cover it shall show a note symbol; while nothing plays it shall say so.
- **R-9:** Buttons the playing app doesn't allow shall look switched off.

### Picture
- **R-10:** "Add picture..." shall open the Windows file dialog for PNG, JPEG, BMP and GIF (first frame). A file that can't be read shall give a short message and add no card.
- **R-11:** The card shall keep the proportions of the picture and come in three sizes, chosen in its menu. "Change picture..." shall replace the picture.
- **R-12:** The program shall store its own scaled copy, so the card survives when the original is moved or deleted. The original shall never be changed.

### Note
- **R-13:** When a note is clicked, the owner shall be able to type, select, copy, paste and undo in any language of the keyboard. The strip at the top drags the note.
- **R-14:** The text shall be saved one second after the last key, when the note loses the focus, and when the program ends. A failed save shall be reported and shall not lose the text on the card.

### Cost and privacy
- **R-15:** With one card of each kind the program shall stay under 40 MB, and near 0% CPU when nothing changes.
- **R-16:** Notes, pictures and positions shall stay in the program's own data folder on this PC. Nothing is sent anywhere, and note text and file names never appear in an error log.

## Design
- **One window per card**, drawn like the top bar. Drawing happens only when something changes.
- **Note:** a small window that holds the standard Windows text field. That gives typing in every language, selection, clipboard and undo without own code. It can't be see-through, so a note has the chosen color but not the opacity.
- **Music:** the listener from I-001 also reads the cover after each change, on its own thread, decodes it only if it is a different one, and keeps only the scaled copy. It runs while the top bar or the card shows the music.
- **Pictures:** decoded and scaled by Windows (WIC). Only the scaled copy stays in memory.
- **Storage:** a `widgets` folder beside the settings: one list with kind, place and size of each card, one text file per note and one image per picture. Files are written next to the old one and then swapped, so a crash leaves the old or the new version.
- **Order of building:** cards that move and remember their place, together with the note; then the picture; then the music card.

## Results (2026-12-23, real mouse and keyboard, full program, separate data folder)
- One card of each kind while a song plays: 24 MB, and 16 ms of CPU time in 10 seconds. A song change with a new cover costs about 40 ms.
- Choosing pictures leaves 0.4 MB behind, because the file dialog runs in a second copy that ends.
- Notes: Latin, Cyrillic, Japanese and emoji are the same after a restart, also when typed right before closing. A failed save kept the old file and the new text, and was made up for by itself.
- Pictures: PNG, JPEG, BMP and GIF; a photo from a phone held sideways is turned upright; a broken file adds nothing; the card survives deleting the original.
- Music: covers of any shape, a cover that is broken or above 8 MB is left out, buttons reach the player once each, a button that isn't allowed does nothing. Tested with a stand-in player; the owner then used it with real music.
- Win+D: the cards stay visible, and lie directly above the desktop again afterwards.
- If the program starts while the desktop is shown, the cards can take up to two seconds to appear.
- The note showed seven colors from black to white correctly, each with readable text, and changed at once with a new choice.
- The owner tried the cards in daily use, and everything worked.
- Not tried: a PC restart, a real Explorer restart, a changed resolution or scaling, signing out with unsaved text.

## Flagged concerns
1. Win+D (R-4) hides ordinary windows, also when they belong to the desktop window. **Solved** in a test on 2026-12-23: Windows brings the window with the desktop icons to the front, and a card placed directly above it stays visible. That change of the front window is an event the program already receives (125 ms after the request in the test).
2. The cover size is not known in advance; an unusually large one must not break R-15, so covers above a limit are skipped.
3. Cards cover desktop icons that lie below them. They don't move icons.

## Decisions
- A note asks before it is removed, the other cards don't: only a note holds something that can't be added again.
- A card that is added while a window covers its place doesn't take the keyboard, or the owner would type unseen. A short message at the tray icon tells where it is.
- When a game changes the resolution, cards move onto the screen but keep their saved place, and return to it afterwards.
- A note whose line in the list is damaged comes back from its text file.
- A save that fails is shown on the note itself and repeated every second, instead of a message box while typing.
- Notes were yellow at first. After the trial the owner chose the color of the bar and dock instead.
- Pictures are copied in small form, not linked, so a moved file doesn't leave an empty card.

## Open questions carried from intent.md
None.
