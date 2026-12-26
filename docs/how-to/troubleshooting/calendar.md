# Calendar

## A thin square line stays around the rounded calendar

Status: active
Verified: 2026-12-26 · Windows 10 19045

**Symptom.** The calendar has rounded corners, but a thin gray line still draws the square corner
outside them. On a dark window it is faint and easy to take for part of the window behind.

**Confirm.** Enlarge the corner and compare with the same spot just before the calendar opens: the
line along the calendar's left and top is new.

**Cause.** Windows gives its flyouts a border along the sides that face the screen. It is drawn
outside the window's shape. Windows creates the calendar hidden, sets the border and then slides it
in; a border that is on when the slide starts stays visible until the slide ends.

**Fix.** `calendar.rs` watches for new windows of the shell, hidden ones too, and switches their
composition effect off at once and then on every look at the calendar. Root-cause fix.

**Applies when / doesn't apply when.** Windows 10 flyouts that are moved or reshaped.

**Why it recurs, and prevention.** It is a race with Windows: one good opening proves nothing. After a
change to the calendar, film its left edge frame by frame over several openings.

**Rejected.** Switching it off once when the calendar first has its size: Windows set it again.
Switching it off again and again only once the calendar is in front: in half the openings the line
still showed during the slide.
