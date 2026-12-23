# Handoff

<!-- Read first every session. Rewritten, never appended. At most 60 lines.
     The session-start hook prints the "Now" block. -->

## Now
- **Active:** intents/I-002-dock-hover, then intents/I-003-desktop-widgets (both intents accepted)
- **Stage:** spec of I-002 is a draft; its prototype works with a simulated mouse
- **Next step:** the owner tries `prototypes/dock-hover` with a real mouse and picks the size; then settle the spec and plan

## Recently changed
- [I-001 intent](intents/I-001-bar-dock-tray/intent.md), [I-001 spec](intents/I-001-bar-dock-tray/spec.md), [I-001 plan](intents/I-001-bar-dock-tray/plan.md)

## Open
- The trial of I-001 passed: start after a PC restart, music player, windows staying clear of the top bar, opacity slider, custom color, fullscreen, an Explorer restart, and memory under 20 MB.
- NiceTaskbar can be uninstalled now; the owner does that.
- GitHub: public repository `MiniLeksi/orbit-studio`, MIT license. Finished changes are uploaded there.
- CI: checks run locally through `scripts/check.ps1`; nothing runs them on GitHub yet.
- Settings and files under `%LOCALAPPDATA%` look different from inside the Claude app than for the owner; never conclude the owner's settings from there.

## Stopped at
2026-12-23: the dock effect prototype is ready to try.
