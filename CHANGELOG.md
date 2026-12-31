# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), [SemVer](https://semver.org/).
One line per entry: `- **<domain>:** what changed ([I-NNN](intents/…) / [ADR-NNNN](docs/adr/…))`.
The why lives in the linked intent or ADR, not here. At each release, versions older than the
last three move to `docs/changelog/vX.Y.md`.

## [Unreleased]
### Added
- **settings:** base app with tray icon, Exit, and taskbar restore after a crash ([I-001](intents/I-001-bar-dock-tray/plan.md))
- **dock, tray:** centered pill-shaped dock and tray pill without the Windows clock ([I-001](intents/I-001-bar-dock-tray/plan.md))
- **dock, settings:** hide or keep the dock when a window is maximized, remembered; hidden in fullscreen ([I-001](intents/I-001-bar-dock-tray/plan.md))
- **dock, tray, settings:** transparent, opaque, blur and acrylic styles, palette, custom and recent colors, opacity slider ([I-001](intents/I-001-bar-dock-tray/plan.md))
- **settings:** Start with Windows, and an install script ([I-001](intents/I-001-bar-dock-tray/plan.md))
- **bar:** top bar with app name, date and clock ([I-001](intents/I-001-bar-dock-tray/plan.md))
- **bar:** CPU and memory ([I-001](intents/I-001-bar-dock-tray/plan.md))
- **bar:** current song with previous, play/pause and next ([I-001](intents/I-001-bar-dock-tray/plan.md))
- **app:** on/off switch for each part ([I-001](intents/I-001-bar-dock-tray/plan.md))
- **dock:** the icon under the mouse grows, with an "Icon effect" switch ([I-002](intents/I-002-dock-hover/plan.md))
- **bar:** a click on the date opens the Windows calendar under it, floating with rounded corners ([I-001](intents/I-001-bar-dock-tray/spec.md))
- **bar:** the song sits in a capsule that opens a floating panel with cover, progress line and buttons ([I-004](intents/I-004-music-island/spec.md))
- **widgets:** sticky notes, pictures and a music card with cover on the desktop, movable and remembered ([I-003](intents/I-003-desktop-widgets/plan.md))
- **recovery:** normal Windows comes back by itself after a crash, the program starts again once, and Ctrl+Alt+Shift+O closes it also when frozen ([I-005](intents/I-005-emergency-exit/plan.md))
### Changed
### Fixed
- **music:** fixed a rare crash that ended the whole program while a playing app reported a change ([I-004](intents/I-004-music-island/spec.md))
- **dock:** no box around the icon, no vanishing dock and no double icon around taskbar previews ([I-002](intents/I-002-dock-hover/spec.md))
- **dock:** icons no longer disappear or get cut off while one is dragged to another place ([I-002](intents/I-002-dock-hover/spec.md))
- **dock:** the icons at the ends of the dock no longer get a cut-out box, also over a moving wallpaper ([I-002](intents/I-002-dock-hover/spec.md))
- **bar:** windows that a program puts at the very top of the screen move below the bar ([I-001](intents/I-001-bar-dock-tray/plan.md))
- **bar:** Exit no longer leaves an empty strip at the top of the screen ([I-005](intents/I-005-emergency-exit/plan.md))
### Removed
