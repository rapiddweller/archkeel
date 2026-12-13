# AD-3627 Reveal story steps on arrival

**Decision.** Extend AD-3626. Studio opens at the first step. The playback state
in `useStory` selects one transition at a time. The board measures the next card
while it is hidden. It moves the arrow tip and reveals the line with the same
distance along the path. On arrival, the board tells the player to advance.
The new card, inspector and progress control then refer to the same step.

**Reason.** A moving marker on a complete line reveals the destination too soon.
A separate timer for the next step can advance the inspector while the arrow
is paused. A mask preserves the dash pattern that identifies the evidence.

**Rejected.** A second layout for playback could move the modules between steps.
The full view and playback use the same grid and the same evidence.

**Limit.** Playback time is for reading. It does not measure execution time.
Reduced motion keeps the step order and skips the animation.

**Checks.** `test_explorer_storyboard_browser.py` checks the hidden destination,
the line and tip in motion, pause, resume, cancellation and reduced motion.
