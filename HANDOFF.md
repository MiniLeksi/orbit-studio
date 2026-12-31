# Handoff

<!-- Read first every session. Rewritten, never appended. At most 60 lines.
     The session-start hook prints the "Now" block. -->

## Now
- **Active:** none
- **Stage:** I-001 to I-005 are done, installed and on GitHub
- **Next step:** the owner tries Ctrl+Alt+Shift+O; other ideas are under "Parked" in [intents/README.md](intents/README.md)

## Recently changed
- [I-005 spec](intents/I-005-emergency-exit/spec.md), [I-005 plan](intents/I-005-emergency-exit/plan.md)
- [I-004 spec](intents/I-004-music-island/spec.md), [I-004 plan](intents/I-004-music-island/plan.md)
- [I-003 spec](intents/I-003-desktop-widgets/spec.md), [I-003 plan](intents/I-003-desktop-widgets/plan.md)
- [I-002 spec](intents/I-002-dock-hover/spec.md), [I-002 plan](intents/I-002-dock-hover/plan.md)

## Open
- Emergency exit: not tried are a PC restart (no crash message expected), "End task" in Task Manager, and a crash while Explorer is down.
- Icon effect: a very faint difference in shade around the enlarged icon can show over a moving wallpaper.
- Crash fix: watch for another crash; real music was read correctly, previous and next were not pressed.
- Music panel: previous and next, a song change while it is open and a fullscreen app have not been tried live.
- Icon effect: it stays off for a few seconds while a preview that was visited is still open.
- Live tests: never start a second copy while one waits or runs ([testing](docs/how-to/troubleshooting/testing.md)).
- Icon effect: the owner tried a real screenshot tool and dragging a file, both normal. Not tried: a real Explorer restart.
- Live test of the effect beside an installed copy: `cargo test --release real_dock -- --ignored --nocapture`, with someone moving the mouse.
- Widgets: open is whether cards and text are back after a PC restart.
- For tests the running Orbit Studio may be closed; start the installed copy again afterwards, from outside the Claude app. Give the test copy its own `LOCALAPPDATA`, so it never touches the owner's notes and settings.
- The trial of I-001 passed: start after a PC restart, music player, windows staying clear of the top bar, opacity slider, custom color, fullscreen, an Explorer restart, and memory under 20 MB.
- NiceTaskbar can be uninstalled now; the owner does that.
- GitHub: public repository `MiniLeksi/orbit-studio`, MIT license. Finished changes are uploaded there.
- CI: checks run locally through `scripts/check.ps1`; nothing runs them on GitHub yet.
- Settings and files under `%LOCALAPPDATA%` look different from inside the Claude app than for the owner; never conclude the owner's settings from there.

## Stopped at
2026-12-31: emergency exit built, tested live and installed. The crash in Windows' media controls of the same day is fixed ([music](docs/how-to/troubleshooting/media.md)).
