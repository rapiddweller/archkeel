# AD-4084 Follow the written type of an associated call

When an inherent implementation lives in a separate module, rustc reports
the operation separately from the type entry. The producer lost the route
of `Alias::read()` even when the import and the owner were unambiguous.

Use the type base of the compiler path for an inherent associated item.
The base and the selected implementation must identify the same owner.
Reuse the written type route and the expansion checks for parameter calls.
Eval still decides which grant applies under AD-2403 and AD-3026.

`test_associated_call_uses_the_written_type_route` checks a renamed
import and a qualified facade. A direct ungranted route must fail.
A glob without an individual route must stay undecided.
