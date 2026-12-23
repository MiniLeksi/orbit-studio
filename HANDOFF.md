# Handoff

<!-- Read first every session. Rewritten, never appended. At most 60 lines.
     The session-start hook prints the "Now" block. -->

## Now
- **Active:** intents/I-002-dock-hover, then intents/I-003-desktop-widgets (both intents accepted)
- **Stage:** I-002 is built and measured; only the owner's trial of the installed program is left (plan T-4)
- **Next step:** the owner installs and tries the icon effect; if it is fine, close I-002, upload, and write the spec of I-003

## Recently changed
- [I-002 spec](intents/I-002-dock-hover/spec.md), [I-002 plan](intents/I-002-dock-hover/plan.md)

## Open
- Not tried yet in the installed program: the "Icon effect" switch, stopping for fullscreen apps, an Explorer restart, and right-clicks, previews and dragging through the enlarged icon. Left clicks work.
- Live test of the effect beside an installed copy: `cargo test --release real_dock -- --ignored --nocapture`, with someone moving the mouse.
- The commits of I-002 are not on GitHub yet; they go up when the owner accepts it.
- The trial of I-001 passed: start after a PC restart, music player, windows staying clear of the top bar, opacity slider, custom color, fullscreen, an Explorer restart, and memory under 20 MB.
- NiceTaskbar can be uninstalled now; the owner does that.
- GitHub: public repository `MiniLeksi/orbit-studio`, MIT license. Finished changes are uploaded there.
- CI: checks run locally through `scripts/check.ps1`; nothing runs them on GitHub yet.
- Settings and files under `%LOCALAPPDATA%` look different from inside the Claude app than for the owner; never conclude the owner's settings from there.

## Stopped at
2026-12-23: the icon effect is part of Orbit Studio; its prototype is deleted.
