# AD-2648: Window approvals follow the operation, not the line

Status: accepted. Implements the owner's round 3 decision for #9 and #39.

A window approval binds one operation in one file. It uses the enclosing item path, normalized
operation text and the ordinal among identical operations in that item. The file or script body is
the item for top-level code. Source coordinates do not enter the approval.

The collector counts ordinals within each physical declaration. The declaration's position can
separate counters during one scan. It does not enter the anchor. The matcher also binds the
number of identical operations in the item. Adding an identical operation to the item reopens
that group. If two declarations produce the same anchor, neither operation can match an approval.

- TypeScript and Dart retain the operation text with the outer whitespace removed. This preserves
  syntax in the operation, including significant line breaks. TypeScript counts inline writes
  across a page. Dart binds a part's operation to the library that owns the part.
- Python uses token-normalized source. A Python writer binds its operation anchor, the full
  normalized statement, and the sorted affected modules. An unbound alias write has an empty
  list and keeps its whole-scope effect. `anchor` replaces `site_id` in the writer witness.
- Rust binds the enclosing item, operation text, ordinal, verified owner and the set of observed
  operations. The receipt gives the signature of a function pointer. For a virtual call it gives
  the receiver type, canonical method path and normalized signature. For a callback handover it
  gives the argument indices and adjusted types of the callbacks the compiler could not bind.
  The source file digests, compiler, target, driver and lockfile still verify the receipt.
  They do not enter the approval digest.

The shared matcher still requires an exact path and a count of one. If the collector cannot
measure the operation, the inventory has a coverage gap. Outside Python import-system reach
remains a coverage gap under AD-2426. Read the live frame again to approve an operation whose
old witness used a source position.

The CLI checks move the source position with comments. They also replace operations, add a
second write, and change a Rust callback signature in a dependency while leaving the call site
and call kind intact.
