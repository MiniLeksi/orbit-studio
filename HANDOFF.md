# Handoff

<!-- Read first every session. Rewritten, never appended. At most 60 lines.
     The session-start hook prints the "Now" block. -->

## Now
- **Active:** intents/I-001-bar-dock-tray
- **Stage:** build (T-1 to T-6 done)
- **Next step:** T-7, CPU and memory in the top bar; the owner installs and tries the current version

## Recently changed
- [I-001 intent](intents/I-001-bar-dock-tray/intent.md), [I-001 spec](intents/I-001-bar-dock-tray/spec.md), [I-001 plan](intents/I-001-bar-dock-tray/plan.md)

## Open
- GitHub: no repository. Nothing is uploaded.
- CI: checks run locally through `scripts/check.ps1`; there is no GitHub repository to run them.
- Not tested yet: `scripts/install.ps1`, a real sign-in, a real Explorer restart (only its announcement was simulated), dragging the opacity slider, the custom color dialog, a real fullscreen game.
- NiceTaskbar must have its own startup turned off, or Orbit Studio refuses to start at sign-in.

## Stopped at
2026-12-23: top bar with app name, date and clock works on the owner's screen.
