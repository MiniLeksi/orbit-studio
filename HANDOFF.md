# Handoff

<!-- Read first every session. Rewritten, never appended. At most 60 lines.
     The session-start hook prints the "Now" block. -->

## Now
- **Active:** intents/I-001-bar-dock-tray
- **Stage:** build (T-1 to T-8 done)
- **Next step:** T-9, a switch for each part and the one-hour measurement; the owner installs and tries the current version

## Recently changed
- [I-001 intent](intents/I-001-bar-dock-tray/intent.md), [I-001 spec](intents/I-001-bar-dock-tray/spec.md), [I-001 plan](intents/I-001-bar-dock-tray/plan.md)

## Open
- GitHub: no repository. Nothing is uploaded.
- CI: checks run locally through `scripts/check.ps1`; there is no GitHub repository to run them.
- Not tested yet: `scripts/install.ps1`, a real sign-in, a real Explorer restart (only its announcement was simulated), dragging the opacity slider, the custom color dialog, a real fullscreen game.
- NiceTaskbar must have its own startup turned off, or Orbit Studio refuses to start at sign-in.

## Stopped at
2026-12-23: the top bar shows app name, music, CPU, memory, date and clock.
