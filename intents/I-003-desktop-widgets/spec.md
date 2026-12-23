---
intent: I-003
status: draft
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
- **R-7:** The music card shall use the color and opacity chosen for the bar and dock; a picture fills its card; a note is yellow with dark text.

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
- **Note:** a small window that holds the standard Windows text field. That gives typing in every language, selection, clipboard and undo without own code. Its color is solid, because this text field can't be see-through.
- **Music:** the listener from I-001 also reads the cover, once per song, on its own thread, and keeps only the scaled copy.
- **Pictures:** decoded and scaled by Windows (WIC). Only the scaled copy stays in memory.
- **Storage:** a `widgets` folder beside the settings: one list with kind, place and size of each card, one text file per note and one image per picture. Files are written next to the old one and then swapped, so a crash leaves the old or the new version.
- **Order of building:** cards that move and remember their place, together with the note; then the picture; then the music card.

## Flagged concerns
1. **Win+D (R-4) is not solved yet.** A test on 2026-12-23 showed that ordinary windows disappear with the desktop shown, also when they belong to the desktop window. Candidate: notice that the desktop came to the front and lift the cards above it until an app returns. This is the first thing to build and test. If it fails, the owner decides whether cards may vanish on Win+D.
2. The cover size is not known in advance; an unusually large one must not break R-15, so covers above a limit are skipped.
3. Cards cover desktop icons that lie below them. They don't move icons.

## Decisions
- A note asks before it is removed, the other cards don't: only a note holds something that can't be added again.
- Pictures are copied in small form, not linked, so a moved file doesn't leave an empty card.

## Open questions carried from intent.md
None.
