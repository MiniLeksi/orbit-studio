# Top bar

## An empty strip stays at the top after the program has gone

Status: active
Verified: 2026-12-31 · Windows 10 19045

**Symptom.** The program is closed, but maximized windows still start below where the top bar was.

**Confirm.** No `orbit-studio` process runs and the work area (`SystemInformation.WorkingArea`)
does not start at 0.

**Cause.** Explorer keeps the space of an app bar whose program has gone until something makes it
work the area out again. Exit did not give the claim back, so this followed every Exit.

**Fix.** Exit releases the claim (`App`'s drop). After a crash the guard claims space and returns it
(`free_left_strip` in `src/top_bar.rs`).

**Applies when / doesn't apply when.** A strip the height of the top bar. Another app bar at the top
keeps its own space and is not this.

**Why it recurs, and prevention.** Anything that registers an app bar has to remove it on every way
out.

**Rejected.** Waiting: the strip was still there after ten seconds.
