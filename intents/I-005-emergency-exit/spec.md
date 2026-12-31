---
intent: I-005
status: approved
---
# Spec: emergency exit

Extends [I-001](../I-001-bar-dock-tray/spec.md) R-12: after a crash the taskbar no longer waits for
the program to be opened again.

## Requirements
- **R-1:** When Orbit Studio ends without having closed itself, the guard shall restore the normal
  taskbar with its clock and auto-hide setting, and free the strip at the top, within 5 seconds.
- **R-2:** When the guard has restored Windows after a crash, it shall start Orbit Studio again once.
- **R-3:** If Orbit Studio crashes again within 10 minutes of that restart, the guard shall restore
  Windows, leave Orbit Studio closed and say so in a message that offers to start it again.
- **R-4:** When Ctrl+Alt+Shift+O is pressed, Orbit Studio shall close as with Exit; if it is still
  running 2 seconds later, the guard shall end it and restore Windows. It is not started again.
- **R-5:** Exit, signing out, shutting down and a start that fails with a message shall not count as
  crashes.
- **R-6:** While waiting, the guard shall use no processor time and less than 3 MB of memory.
- **R-7:** The tray menu shall show the key combination beside Exit, and leave it out when another
  program already has those keys.
- **R-8:** Getting back to normal Windows, and starting Orbit Studio again, shall never need the tray
  icon: it disappears with the program.

## Design
- **One program, two roles.** Started as usual, it is the guard: it takes the single-instance lock
  and the keys, starts a second copy of itself as the app, and waits. The guard paints nothing and
  listens to nothing, so there is little in it that can crash.
- **Why a second process:** a crash from damaged memory, like the one in
  [music](../../docs/how-to/troubleshooting/media.md), ends a process without running its own
  cleanup, so the cleanup has to come from outside.
- **Telling a crash from a normal end:** after giving the taskbar back, the app signals the guard
  before it leaves. Ending without that signal is a crash.
- **Restoring:** the same code and saved original as Exit uses; the top strip is freed the way a
  start already frees one left behind.
- **Tests:** what the guard does after each kind of end is decided in one place without Windows
  calls and tested there. Live: end the app by force, freeze it and press the keys, Exit, install.

## Results
Tried on the real taskbar on 2026-12-31. A crash from damaged memory (error 0xc0000374, a throwaway
copy) and ending the program by force were rescued in under a second, with clock, icons, auto-hide
and top strip back, and the program started again. A second crash showed the message; both its
answers work. The keys ended a healthy and a frozen program (3 s), Exit and the sign-out message led
to no restart, and the guard used 1.4 MB and no processor time in 30 s. Not tried: a real sign-out or
restart of the PC, "End task" in Task Manager, a crash while Explorer is not running, and a crash
that makes Windows write its report first.

## Flagged concerns
- Task Manager will show two Orbit Studio processes. Ending both at once leaves no rescue; opening
  the program again still cleans up. Whether "End task" on the app ends both is to be tried.
- A freeze is not noticed by itself; the keys are the way out.
- Windows may first write its crash report, which can delay the rescue by some seconds.
- Without Explorer there is no taskbar to restore. The guard keeps trying for a minute; after that
  the next start cleans up.

## Decisions
- Restart once, then stay closed: one rare crash is invisible, a repeating one cannot loop.
- Not Windows' own restart registration: it needs a minute of running first and restores nothing by
  itself.

## Open questions carried from intent.md
None. Restarting once and the key combination were accepted with the intent.
