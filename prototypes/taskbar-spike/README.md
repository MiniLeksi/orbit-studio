# taskbar-spike (throwaway)

Answers the open concerns in the [I-001 spec](../../intents/I-001-bar-dock-tray/spec.md). Delete it afterwards.
Exit NiceTaskbar first. It restores the taskbar after 60 seconds, or on Ctrl+C.

- `cargo run --release -- run smooth hide`: smooth background, dock hides when a window is maximized
- `cargo run --release -- run cut hide`: corners cut by Windows
- `cargo run --release -- run smooth keep`: dock stays and stretches to full width
- `cargo run --release -- restore`: puts the taskbar back after a crash
- `cargo run --release -- inspect`: reads the layout, changes nothing
