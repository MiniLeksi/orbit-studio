# Handoff

<!-- Read first every session. Rewritten, never appended. At most 60 lines.
     The session-start hook prints the "Now" block. -->

## Now
- **Active:** intents/I-001-bar-dock-tray
- **Stage:** build (all tasks done and installed; the owner's trial is nearly finished)
- **Next step:** the owner tries a fullscreen game or video and an Explorer restart, then uninstalls NiceTaskbar; after that I-001 can be marked done

## Recently changed
- [I-001 intent](intents/I-001-bar-dock-tray/intent.md), [I-001 spec](intents/I-001-bar-dock-tray/spec.md), [I-001 plan](intents/I-001-bar-dock-tray/plan.md)

## Open
- Passed in the trial so far: start after a PC restart, music player, T-10, opacity slider, custom color, memory target.
- NiceTaskbar stays installed until the trial is finished.
- GitHub: public repository `MiniLeksi/orbit-studio`. MIT license.
- CI: checks run locally through `scripts/check.ps1`; nothing runs them on GitHub yet.
- Not tested yet: a real Explorer restart (only its announcement was simulated), a real fullscreen game or video.
- Settings and files under `%LOCALAPPDATA%` look different from inside the Claude app than for the owner; never conclude the owner's settings from there.

## Stopped at
2026-12-23: T-10 is installed and working.
