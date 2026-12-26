# Dock

## The icon at an end of the dock shows in a cut-out box

Status: active
Verified: 2026-12-26 · Windows 10 19045

**Symptom.** The enlarged icon at the left or right end of the dock has wallpaper across the top and
bottom of its button, or a fade from the dock's color to the wallpaper's, and the dock's color in the
middle.

**Confirm.** Two kinds. Move several times between the last two icons, staying 0.2 to 0.7 seconds on
each. Or rest on the last icon for five seconds over a moving wallpaper (Wallpaper Engine or alike).
Look above and below the last icon.

**Cause.** The background behind a covered button was guessed by blending the columns beside it. At
an end of the dock the outer column runs through the rounded corner, so the blend is wrong there.
Such a guess got on screen two ways: stored as if it had been read, when it arrived after the button
was uncovered again, and drawn whenever something behind the dock changed, which a moving wallpaper
does all the time.

**Fix.** Only a background that was read is stored. A change behind the dock is applied to the
background as last read: only the difference seen beside the button is blended across.

**Applies when / doesn't apply when.** A box only while a window moves behind the dock is the short
correction described in I-002, not this. A very faint difference in shade over a moving wallpaper is
the limit of the approximation.

**Why it recurs, and prevention.** Test with something moving behind the dock, and rest on an icon
for several seconds: quick sweeps over a still wallpaper never showed the second kind. The pictures are taken on another thread, so what was covered when
one was asked for can differ from what is covered when it arrives. Judge a picture by the former.

**Rejected.** Making the dock longer past its last icon: it changes the look and leaves the estimate
in place.
