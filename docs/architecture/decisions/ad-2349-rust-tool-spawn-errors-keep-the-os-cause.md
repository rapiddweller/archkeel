# AD-2349 Rust tool spawn errors keep the OS cause

**Status.** Accepted. Amends AD-1047.

**Decision.** When a Rust facts tool process cannot start, keep the typed OS error in the
refusal. The test diagnostic shows its error kind and OS error number. The production refusal
text does not change. The facts remain unavailable and the gaps remain open.

**Reason.** The OS cause makes a transient test failure distinguishable from a missing
executable. The production text stays stable because it is part of a gap ID.

**Rejected.** Discard the OS error and report a general refusal. This hides the cause.

**Limit.** A process that starts but fails still gives the existing stage-specific refusal.
The fake-tool test lock does not cover processes started by other test modules.

**Test.** The missing-executable test checks the error kind and OS error number.
