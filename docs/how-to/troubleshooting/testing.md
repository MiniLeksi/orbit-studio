# Testing

## A test copy shows no icon effect or does not start

Status: active
Verified: 2026-12-26 · Windows 10 19045

**Symptom.** A live test reports that no icon grows, sometimes without a single line from a log in the
effect. It looks like a fault of the change under test and comes and goes.

**Confirm.** `Get-Process orbit-studio` shows more than the one copy under test, or a message box
"Orbit Studio is already running" is open.

**Cause.** A second copy shows that message and keeps its handle on the single-instance mutex until
the message is closed. A copy started meanwhile only shows the same message.

**Fix.** Close the messages. Not a change to the program.

**Applies when / doesn't apply when.** Tests that close and start the program.

**Why it recurs, and prevention.** Start the installed copy only when no test is waiting or running,
and count the processes before a test.

**Rejected.** Suspecting the effect's window order: the installed version failed the same way.
