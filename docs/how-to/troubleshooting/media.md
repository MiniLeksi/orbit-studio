# Music

## The whole program vanishes after hours or days of running

Status: active
Verified: 2026-12-31 · Windows 10 19045

**Symptom.** The bar, dock, tray pill and widgets disappear at once. The Application event log has
`orbit-studio.exe`, `ntdll.dll`, exception `0xc0000374` (heap corruption).

**Confirm.** The dump in `%LOCALAPPDATA%\CrashDumps` shows the music thread releasing a playback
info or timeline object in `Windows.Media.MediaControl.dll`, and the heap reports a block freed
twice. A program that reads them in a loop, while a stand-in player sends changes every few
milliseconds, ends this way within half a minute.

**Cause.** `GetPlaybackInfo` and `GetTimelineProperties` hand out the object the session keeps,
without protecting it from an update that replaces it on another thread. Asked at that moment, it is
later freed twice. This is a reading of the behaviour, not something Microsoft states; another
program arrived at the same one ([TrayKey pull request 20](https://github.com/pjyema/TrayKey/pull/20)).

**Fix.** Both are read inside the session's own change events and remembered. One direct read is left:
for a session that has told nothing 0.3 seconds after it appeared, such as a paused app.

**Applies when / doesn't apply when.** Any code that asks a media session for its state. Asking for
the song, the cover or the list of sessions outside an event did not crash in millions of tries.

**Why it recurs, and prevention.** The calls look harmless and fail rarely in daily use. Never add
a call to either outside an event handler. To test a change here, use a stand-in player
(`SystemMediaTransportControls`) that changes its timeline and state every 2 ms, and read in a loop
beside it. The real program asks far less often, so surviving the same player proves little.
