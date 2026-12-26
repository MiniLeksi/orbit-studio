# Dock

## The icon at an end of the dock shows in a cut-out box

Status: active
Verified: 2026-12-26 · Windows 10 19045

**Symptom.** The enlarged icon at the left or right end of the dock has wallpaper across the top and
bottom of its button, and the dock's color only in the middle. It depends on how the mouse moved
there.

**Confirm.** Move several times between the last two icons, staying 0.2 to 0.7 seconds on each, and
look above and below the last icon.

**Cause.** The background behind a covered button is estimated from the columns beside it. At an end
of the dock the outer column runs through the rounded corner. An estimate made while the button was
covered was stored as if it had been read, when it arrived after the button was uncovered again.

**Fix.** A background says whether it was read or estimated, and only a read one is stored.

**Applies when / doesn't apply when.** A box only while a window moves behind the dock is the short
correction described in I-002, not this.

**Why it recurs, and prevention.** The pictures are taken on another thread, so what was covered when
one was asked for can differ from what is covered when it arrives. Judge a picture by the former.

**Rejected.** Making the dock longer past its last icon: it changes the look and leaves the estimate
in place.
