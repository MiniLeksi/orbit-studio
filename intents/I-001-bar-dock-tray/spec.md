---
intent: I-001
status: approved
---
# Spec: top bar, floating dock and tray pill

The owner approved this design on 2026-12-23 and settled R-7 and the corner style after trying the prototype.

## Requirements
- **R-1:** The top bar shall show the active app's name on the left, music in the middle, and CPU, memory, date and clock on the right.
- **R-2:** When a window is maximized, the top bar shall stay visible and the window shall start below it.
- **R-3:** When a window is truly fullscreen, the top bar, dock and tray pill shall all hide.
- **R-4:** The dock shall be the real Windows taskbar, centered, rounded and floating.
- **R-5:** The tray pill shall show the real tray icons at the bottom right, without the Windows clock.
- **R-6:** When a window is maximized and "Hide the dock" is set (default), the dock and tray pill shall slide away and return when the mouse touches the bottom edge.
- **R-7:** When a window is maximized and "Keep the dock visible" is set, the dock and tray pill shall keep their pill shape and windows shall stop above them.
- **R-8:** When the R-6/R-7 setting changes, it shall apply immediately and be remembered.
- **R-9:** The user shall be able to choose transparent, opaque, blur or acrylic, a palette or custom color, recent colors and opacity.
- **R-10:** When media is playing in an app that reports it to Windows, the top bar shall show the song with previous, play/pause and next; otherwise it shall hide the music area. The buttons later moved to the panel of [I-004](../I-004-music-island/spec.md).
- **R-11:** The tray menu shall offer an on/off switch for each part, the R-6/R-7 setting, the styles, "Start with Windows" and Exit.
- **R-12:** When the program exits, it shall restore the normal taskbar. After a crash, reopening the program or restarting Explorer shall do the same.
- **R-13:** When a normal window with a title bar lies under the top bar, it shall move below it, unless the user is dragging it. (Added in the full-day trial.)
- **R-14:** A click on the date or clock in the top bar shall open the Windows calendar floating under it, with rounded corners, and another click shall close it. (Added in daily use.)

## Flagged concerns
1. Blur with smooth corners: solved. The blur is cut one pixel inside a painted pill whose soft edge hides the steps.
2. Flicker: none visible in the prototype. Check again in the real app.
3. Explorer may undo centering and color when apps open or Explorer restarts; both must be reapplied without flicker.
4. Hiding the Windows clock: solved. The tray parts left of it are shifted to close the gap.

## Prototype findings (2026-12-23)
- The dock and tray pill both appear as separate rounded shapes on the real taskbar.
- All seven runs restored the taskbar; auto-hide was back to its original state afterwards.
- CPU was 0.67-1.22% of one core with 15 ms polling. The real app should react to window events instead.
- Without blur, text from the window behind shows through the dock and is distracting.
- Stretching the dock next to maximized windows (the first version of R-7) makes its shape look inconsistent.
- Painted corners are smoother than corners cut by Windows, and the tray icons stay clickable.

## Decisions
- Rust, single executable: light, and the toolchain is already installed.
- Tray icons stay in the real tray: Windows has no official way to read other apps' tray icons.
- The dock hides by default when maximized: more usable height than the standard taskbar.
- The dock is always a pill, also with a maximized window: the stretch looked like a glitch.
- Corners are painted on a backdrop behind a transparent taskbar, not cut by Windows: smoother.
- Hiding uses Windows' own auto-hide: it slides, returns at the bottom edge and frees the space for other windows.
- The main thread never waits for Explorer during normal use: Explorer answers nothing while the taskbar slides, which made the pills appear late. Icon widths are measured on their own thread.
- On exit Explorer is sent a tray settings change: it shrinks a hidden clock to zero width and otherwise never brings it back.
- Acrylic is our own frosted look (blur, haze and grain): the Windows acrylic effect ignores the pill shape and tints the whole strip.
- The defaults are blur, dark purple #2D1060 and 75% opacity, matching the previous NiceTaskbar setup.
- The program runs from `%LOCALAPPDATA%\Programs\Orbit Studio`, copied there by `scripts/install.ps1`, so building a new version never touches the running copy.
- "Start with Windows" uses the current user's Run list and counts as off when Task Manager turned it off.
- The top bar reserves its space as a Windows "app bar", 28 pixels high at 100% scaling, and shares the dock's style, color and opacity.
- After a crash the guard of [I-005](../I-005-emergency-exit/spec.md) restores Windows, the strip at the top included.
- Date words follow the display language of Windows; the time follows the user's regional format.
- CPU and memory update every 2 seconds. CPU is the busy share of all cores together.
- Music: an app that is playing wins; otherwise the app Windows considers current is shown, also while paused, so play can be pressed.
- The song is read again 0.3 seconds after each change and every 5 seconds. The play/pause symbol was wrong once in about 30 presses before this; the cause was never caught, so this is a safeguard and not a proven fix.
- Dock off gives back the normal Windows taskbar, and the tray pill goes with it: the tray icons, ours included, must stay within reach.
- Tray pill off removes only the pill behind the tray icons.
- The Windows clock is hidden only while the top bar shows one (this narrows R-5), so there is always a clock.
- Top bar off frees its space. The program claims and returns that space once at every start, because that makes Explorer drop a strip left by a crash.
- Windows keeps only maximized and snapped windows clear of the top bar. A program that puts its window back at a remembered place, as Discord does, stays under it, so the app moves such windows itself (R-13). A tall window is shortened to end where the dock starts.
- A program that puts its window straight back is moved three times and then left alone, so the two never fight over it.
- The calendar is the one Windows shows for its own clock, which the top bar replaces. It is opened with Windows' shortcut for it (Win+Alt+D) and then moved under the date; Windows opens it where its clock was. Its window has no width at first, so it is moved once it has one. A calendar of our own was not built. Expected but not tested: nothing opens while a program run as administrator is in front, because Windows refuses the keys.
- The calendar gets the dock's corner radius and gap. Windows cuts its corners, so their edge is not smoothed like the dock's. The thin line Windows draws along its two outer sides stays square, so it is switched off. It has to be off before the calendar starts sliding in, so the calendar is found while Windows still has it hidden, and the line is switched off again and again from then on, because Windows draws it anew. The corners are cut again if the calendar changes size.
