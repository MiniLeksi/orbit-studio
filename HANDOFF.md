# Handoff

<!-- Read first every session. Rewritten, never appended. At most 60 lines.
     The session-start hook prints the "Now" block. -->

## Now
- **Active:** intents/I-001-bar-dock-tray
- **Stage:** build (all tasks T-1 to T-9 done; the owner's full-day trial is still open)
- **Next step:** the owner turns off NiceTaskbar's own startup, runs `scripts/install.ps1` in their own terminal, ticks "Start with Windows" and uses it for a full day with a PC restart

## Recently changed
- [I-001 intent](intents/I-001-bar-dock-tray/intent.md), [I-001 spec](intents/I-001-bar-dock-tray/spec.md), [I-001 plan](intents/I-001-bar-dock-tray/plan.md)

## Open
- Full-day trial: look at memory at the end of the day (it was 18.8 to 19.5 MB over one hour, see the plan). NiceTaskbar stays installed until the trial went well.
- GitHub: no repository. Nothing is uploaded.
- CI: checks run locally through `scripts/check.ps1`; there is no GitHub repository to run them.
- Not tested yet: real mouse clicks on the music buttons, controlling Spotify itself, `scripts/install.ps1`, a real sign-in, a real Explorer restart (only its announcement was simulated), dragging the opacity slider, the custom color dialog, a real fullscreen game.
- NiceTaskbar must have its own startup turned off, or Orbit Studio refuses to start at sign-in.

## Stopped at
2026-12-23: the one-hour measurement is recorded in the plan; nothing is installed yet.
