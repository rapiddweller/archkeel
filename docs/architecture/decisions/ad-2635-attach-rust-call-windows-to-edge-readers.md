# AD-2635: Attach Rust call windows to edge readers

Superseded in part by [AD-1800](ad-1800-rules-decide-doors-and-the-frame-lists-open-windows.md),
[AD-2260](ad-2260-doors-and-windows-the-one-model.md) and [AD-2280](ad-2280-an-unapproved-window-is-a-fail.md).
Since commit `298a7c4bc` ("Separate written verdicts from runtime windows", 2026-12-03) a linked open window
no longer makes a passing rule or UML comparison UNKNOWN: the door verdict stays PASS or FAIL, the frame lists the
window with its link, and the rule `WINDOWS-ACCEPTED` fails (an unapproved window is a FAIL). The sentence
"A linked open window makes an otherwise passing rule or UML comparison UNKNOWN" is not current.
The rest of this record stays: a verified runtime call adds the edge of its caller, an exact approval gives
CONDITIONAL PASS, and a proven violation remains FAIL.

A verified runtime call can add an outgoing edge from its caller.
The model gives its window the same edge effect as other runtime
windows. Rules and UML link to that window through their existing
edge reading. An open window fails the window rule. A linked open
window makes an otherwise passing rule or UML comparison UNKNOWN.
An exact approval makes it CONDITIONAL PASS if no other hold applies.
A proven violation remains FAIL.

A matching release call replaces a written closure gap only if the
model can identify the window. A digest alone does not identify it.
The replacement stays within its compiler configuration.

The CLI checks the affected door rules and UML with one erased call.
An exact approval supplies a premise to each passing reader. The
mixed-configuration control keeps a gap and a proven door from the
same site. The collection tests check the match and its limits.
