---
intent: I-001
status: draft
---
# Spec: top bar, floating dock and tray pill

The owner approved this design on 2026-12-23. It stays a draft until the prototype has
settled the flagged concerns.

## Requirements
- **R-1:** The top bar shall show the active app's name on the left, music in the middle, and CPU, memory, date and clock on the right.
- **R-2:** When a window is maximized, the top bar shall stay visible and the window shall start below it.
- **R-3:** When a window is truly fullscreen, the top bar, dock and tray pill shall all hide.
- **R-4:** The dock shall be the real Windows taskbar, centered, rounded and floating.
- **R-5:** The tray pill shall show the real tray icons at the bottom right, without the Windows clock.
- **R-6:** When a window is maximized and "Hide the dock" is set (default), the dock and tray pill shall slide away and return when the mouse touches the bottom edge.
- **R-7:** When a window is maximized and "Keep the dock visible" is set, the dock shall stretch to full width and windows shall stop above it.
- **R-8:** When the R-6/R-7 setting changes, it shall apply immediately and be remembered.
- **R-9:** The user shall be able to choose transparent, opaque, blur or acrylic, a palette or custom color, recent colors and opacity.
- **R-10:** When media is playing in an app that reports it to Windows, the top bar shall show the song with previous, play/pause and next; otherwise it shall hide the music area.
- **R-11:** The tray menu shall offer an on/off switch for each part, the R-6/R-7 setting, the styles, "Start with Windows" and Exit.
- **R-12:** When the program exits, it shall restore the normal taskbar. After a crash, reopening the program or restarting Explorer shall do the same.

## Flagged concerns
The prototype answers the first three:
1. Do rounded corners look smooth? Fallback: draw a smooth background behind the icons.
2. Can the tray be its own pill? Fallback: keep it attached to the dock.
3. Does hiding the dock make windows flicker? Fallback: R-7 as default.
4. Explorer may undo centering and color when apps open or Explorer restarts; both must be reapplied without flicker.

## Prototype findings (2026-12-23)
- The dock and tray pill both appear as separate rounded shapes on the real taskbar.
- All seven runs restored the taskbar; auto-hide was back to its original state afterwards.
- CPU was 0.67-1.22% of one core with 15 ms polling. The real app should react to window events instead.
- Without blur, text from the window behind shows through the dock and is distracting.
- Stretching the dock next to maximized windows (the first version of R-7) makes its shape look inconsistent.
- Not yet confirmed: corner smoothness, tray clicks, flicker.

## Decisions
- Rust, single executable: light, and the toolchain is already installed.
- Tray icons stay in the real tray: Windows has no official way to read other apps' tray icons.
- The dock hides by default when maximized: more usable height than the standard taskbar.
