# dock-hover (throwaway)

Answers one question for [I-002](../../intents/I-002-dock-hover/intent.md): can a dock icon grow under the
mouse smoothly and sharply without touching Explorer? Delete it afterwards. Runs beside Orbit Studio.

- `cargo run --release -- run 130`: follows the real mouse for three minutes, or until Ctrl+C
- `cargo run --release -- demo 130`: pretends the mouse visits every icon and prints timings
- `cargo run --release -- sheet 130 out.bmp`: saves a picture of every icon, normal and enlarged
