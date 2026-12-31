# Orbit Studio

Light Windows 10 top bar, floating dock, tray pill and desktop widgets in one Rust program

## Getting started
Exit NiceTaskbar first, then build with `cargo build --release` and install with
`powershell -ExecutionPolicy Bypass -File scripts/install.ps1`. Quit from the planet icon in the tray.

**If something goes wrong:** Ctrl+Alt+Shift+O closes Orbit Studio and brings normal Windows back,
also when it is frozen. After a crash, Windows is put back by itself and Orbit Studio starts again once.
All checks: `powershell -ExecutionPolicy Bypass -File scripts/check.ps1`

## Documentation
- [docs/](docs/README.md): tutorials, how-to guides, reference, explanation, decisions (ADRs)
- [intents/](intents/README.md): what is being built and why
- [CHANGELOG.md](CHANGELOG.md)

## License
[MIT](LICENSE)
