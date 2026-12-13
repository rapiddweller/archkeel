# AD-3979 Check active operation signatures by default

The absence of an authored rule hid signature drift (#2617). The check of AD-3977 now
includes active, explicitly declared operation and method signatures. It uses the same
binding relation and Eval comparison as an authored rule. This supersedes the rule
selection limit of AD-3527 and AD-3636. Do not infer a method binding from its owner.

Compare parameter names and order, default presence, mapped annotations, return and async.
Marker 6 cannot state a Python positional-only or keyword-only restriction. Report the
observed restriction as UNKNOWN instead of assuming agreement. Keep errors and async
without a signature on hold. An unmeasured annotation does not cancel a measured mismatch.

Python previously omitted repeated definitions. This made a real overload group look
absent on DATAMIMIC CE. Preserve the binding sites without claiming one signature.
Selecting the last definition would guess which form the contract describes.

`signatures_without_a_rule`, `scan_v6_tests` and the Python door tests cover agreement,
drift, overloads, restricted parameters, `Any`, missing bindings and separate error holds.
