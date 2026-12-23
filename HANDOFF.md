# Handoff

<!-- Read first every session. Rewritten, never appended. At most 60 lines.
     The session-start hook prints the "Now" block. -->

## Now
- **Active:** intents/I-001-bar-dock-tray
- **Stage:** build (all tasks done; the owner's full-day trial is running)
- **Next step:** the owner chooses Exit, runs `scripts/install.ps1` again to get T-10, and finishes the trial

## Recently changed
- [I-001 intent](intents/I-001-bar-dock-tray/intent.md), [I-001 spec](intents/I-001-bar-dock-tray/spec.md), [I-001 plan](intents/I-001-bar-dock-tray/plan.md)

## Open
- Passed in the trial so far: start after a PC restart, music player.
- T-10 was tried on two real windows, but not yet in the installed program or with Discord itself.
- Full-day trial: look at memory at the end of the day (it was 18.8 to 19.5 MB over one hour, see the plan). NiceTaskbar stays installed until the trial went well.
- GitHub: public repository `MiniLeksi/orbit-studio`. It has no license yet, so others may read the code but not reuse it.
- CI: checks run locally through `scripts/check.ps1`; nothing runs them on GitHub yet.
- Not tested yet: a real Explorer restart (only its announcement was simulated), dragging the opacity slider, the custom color dialog, a real fullscreen game.
- Settings and files under `%LOCALAPPDATA%` look different from inside the Claude app than for the owner; never conclude the owner's settings from there.

## Stopped at
2026-12-23: windows under the top bar are fixed; the owner has to install the new build.
