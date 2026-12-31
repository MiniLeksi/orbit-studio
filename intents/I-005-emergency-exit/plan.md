---
intent: I-005
status: done
---
# Plan: emergency exit

## Context
When Orbit Studio crashes, the taskbar stays see-through with centered icons and no clock, an empty
strip stays at the top, and the tray icon is gone. The approved design
(`intents/I-005-emergency-exit/spec.md`, R-1 to R-8) adds a second process that restores Windows
from outside, plus Ctrl+Alt+Shift+O.

## Approach
One program, two roles. Started as usual, `orbit-studio.exe` is the **guard**: it holds the
single-instance lock and the keys, starts `orbit-studio.exe --app <guard id>` as the program you see,
and only waits. When the app ends without having signalled a normal end, the guard gives Windows
back.

- **Normal end signal:** a named Windows event the app sets after `app::run` returns, and in the
  sign-out message (`WM_ENDSESSION`) in `src/app.rs`.
- **Both processes hold the lock**, so a second copy can't start even if the guard is ended.
- **Restoring reuses what exists:** the body of `App::give_back_taskbar` (`src/app.rs`, with
  `Taskbar::restore` and `recovery`) becomes a function both use; the top strip is freed with the
  claim-and-return calls of `TopBar` (`src/top_bar.rs`). No Explorer: retry for a minute.
- **Keys:** `RegisterHotKey` in the guard. Press: `WM_CLOSE` to the app, wait 2 s, then end it.
- **If the guard can't start the app process,** it runs the app itself, unguarded, as today.

## Touches
- `src/guard.rs` (new: waiting, rules, restart, message, keys)
- `src/main.rs` (the two roles)
- `src/app.rs`, `src/taskbar.rs`, `src/top_bar.rs` (shared restore, sign-out signal)
- `src/menu.rs` (keys beside Exit)
- Added while testing: `App`'s drop now gives the top strip back, since Exit had been leaving it.
- `Cargo.toml` only if a Windows feature is missing

## Tasks
- [x] T-1: Rules for what follows each end of the app, without Windows calls: leave, restore and
  restart, restore and ask, restore only (covers R-2, R-3, R-4, R-5; test: every case, including
  the 10-minute limit)
- [x] T-2: Normal-end signal and restoring Windows from outside (covers R-1, R-5; test: signal is
  seen only when set; existing recovery tests)
- [x] T-3: Guard and app roles, restart once, message that offers to start again, keys (covers R-1
  to R-6, R-8; test: live, below)
- [x] T-4: Tray menu shows the keys beside Exit, only when they are ours (covers R-7; test: the
  label with and without)
- [x] T-5: Live tests, checks, docs, install, commit and upload (covers all)

## Risks and rollback
- A fault in the guard could stop the program from starting. The guard stays small, and the live
  tests run before anything is installed.
- Ending "Orbit Studio" in Task Manager may end both processes; then nothing restores until the
  program is opened again.
- Rollback: revert the commit and install again. No saved data changes.

## Verification
1. `powershell -ExecutionPolicy Bypass -File scripts/check.ps1`.
2. Live, with the new build and its own `LOCALAPPDATA` (your notes and settings untouched). Orbit
   Studio is closed for this and started again afterwards. The taskbar changes a few times, and the
   keys are pressed by script.
   - End the app by force: clock, icons, auto-hide and top strip are back within 5 s, then it
     restarts.
   - End it again: message, stays closed, Windows normal; "start again" works.
   - Freeze it, press the keys: ended and restored.
   - Keys and Exit on a healthy app: both processes end, no restart.
   - Sign-out message, then end: no rescue.
   - Guard memory and processor time while waiting.
3. Install, then confirm the installed copy runs as guard plus app.
4. Left for you: try "End task" in Task Manager, and see that a PC restart shows no crash message.

Docs in the same commit: `GLOSSARY.md` (guard), `README.md` (the keys), `CHANGELOG.md`, the I-001
spec line about the leftover top strip, I-005 plan and spec results, `HANDOFF.md`.
