# Handoff

<!-- Read first every session. Rewritten, never appended. At most 60 lines.
     The session-start hook prints the "Now" block. -->

## Now
- **Active:** intents/I-003-desktop-widgets (intent accepted)
- **Stage:** I-002 is done and on GitHub; I-003 has no spec yet
- **Next step:** write the spec of I-003 and have the owner approve it

## Recently changed
- [I-002 spec](intents/I-002-dock-hover/spec.md), [I-002 plan](intents/I-002-dock-hover/plan.md)

## Open
- Icon effect, not tried: dragging a file onto an enlarged icon, a real Explorer restart, a real screenshot tool. If the effect ever hides by itself, see the results in the I-002 spec.
- Live test of the effect beside an installed copy: `cargo test --release real_dock -- --ignored --nocapture`, with someone moving the mouse.
- For tests the running Orbit Studio may be closed; start the installed copy again afterwards, from outside the Claude app.
- The trial of I-001 passed: start after a PC restart, music player, windows staying clear of the top bar, opacity slider, custom color, fullscreen, an Explorer restart, and memory under 20 MB.
- NiceTaskbar can be uninstalled now; the owner does that.
- GitHub: public repository `MiniLeksi/orbit-studio`, MIT license. Finished changes are uploaded there.
- CI: checks run locally through `scripts/check.ps1`; nothing runs them on GitHub yet.
- Settings and files under `%LOCALAPPDATA%` look different from inside the Claude app than for the owner; never conclude the owner's settings from there.

## Stopped at
2026-12-23: I-002 is finished; the icon effect passed its tests in the full program.
