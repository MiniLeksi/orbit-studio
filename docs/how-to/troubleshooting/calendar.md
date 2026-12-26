# Calendar

## A thin square line stays around the rounded calendar

Status: active
Verified: 2026-12-26 · Windows 10 19045

**Symptom.** The calendar has rounded corners, but a thin gray line still draws the square corner
outside them. On a dark window it is faint and easy to take for part of the window behind.

**Confirm.** Enlarge the corner and compare with the same spot just before the calendar opens: the
line along the calendar's left and top is new.

**Cause.** Windows gives its flyouts a border along the sides that face the screen. It is drawn
outside the window's shape, and Windows sets it again while the calendar slides in.

**Fix.** `calendar.rs` switches the window's composition effect off on every look at the open
calendar, not once. Root-cause fix.

**Applies when / doesn't apply when.** Windows 10 flyouts that are moved or reshaped.

**Why it recurs, and prevention.** It depends on when Windows sets the border. After a change to the
calendar, look at an enlarged corner a second after opening.

**Rejected.** Switching it off once when the calendar first has its size: Windows set it again.
