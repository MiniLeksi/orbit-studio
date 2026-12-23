# Handoff

<!-- Read first every session. Rewritten, never appended. At most 60 lines.
     The session-start hook prints the "Now" block. -->

## Now
- **Active:** intents/I-003-desktop-widgets (approved, built)
- **Stage:** T-1 to T-5 are done and tested; T-6 waits for the owner's trial. Committed, not on GitHub yet
- **Next step:** the owner installs it with `scripts/install.ps1` and tries it; then tick T-6, set I-003 to done and upload

## Recently changed
- [I-003 spec](intents/I-003-desktop-widgets/spec.md), [I-003 plan](intents/I-003-desktop-widgets/plan.md)
- [I-002 spec](intents/I-002-dock-hover/spec.md), [I-002 plan](intents/I-002-dock-hover/plan.md)

## Open
- Icon effect: the owner tried a real screenshot tool and dragging a file, both normal. Not tried: a real Explorer restart.
- Live test of the effect beside an installed copy: `cargo test --release real_dock -- --ignored --nocapture`, with someone moving the mouse.
- For tests the running Orbit Studio may be closed; start the installed copy again afterwards, from outside the Claude app. Give the test copy its own `LOCALAPPDATA`, so it never touches the owner's notes and settings.
- The trial of I-001 passed: start after a PC restart, music player, windows staying clear of the top bar, opacity slider, custom color, fullscreen, an Explorer restart, and memory under 20 MB.
- NiceTaskbar can be uninstalled now; the owner does that.
- GitHub: public repository `MiniLeksi/orbit-studio`, MIT license. Finished changes are uploaded there.
- CI: checks run locally through `scripts/check.ps1`; nothing runs them on GitHub yet.
- Settings and files under `%LOCALAPPDATA%` look different from inside the Claude app than for the owner; never conclude the owner's settings from there.

## Stopped at
2026-12-23: the desktop widgets are built and tested; the owner has not tried them yet.
