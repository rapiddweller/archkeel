# AD-2639: Bind window approvals to the observed operation

Status: accepted. Implements the owner's round 2 decision for #39.

For the current anchor and compiler witness, see
[AD-2648](ad-2648-window-approvals-follow-the-operation-not-the-line.md).

A contract approves one observed operation per member. Require an exact path and a count of one.
Keep the matcher in the model. A name set cannot identify a write, and a receipt cannot identify
which part of a build changed a call.

- A loaded TypeScript script gives one site per written global operation. The witness records
  the source position and the full operation text with its outer whitespace removed. A computed
  property name is valid evidence of a write. If the operation cannot be measured, record a
  coverage gap. Relative file loads still require the static serving premise in AD-2460.
- A Rust call binds its caller and source span, verified owner module, compiler-observed call
  kinds, and the digest of the source file that holds the span. The approval also binds the
  compiler-observed expression. Compiler version and lockfile digest verify the receipt. Neither
  enters the approval digest. A change to another file leaves the approval in place when the
  observed facts for this call do not change.
- A Python import-system operation binds its exact position and token-normalized source. A Python
  writer already binds its unique site ID, token-normalized statement, and sorted affected modules.
  Keep that witness and its count of one. Outside import-system reach stays a gap under AD-2426.

The loader refuses the former TypeScript name set and Python import-system statement group.
Read the live frame again to approve an exact operation.

## Checks

The CLI checks in `tests/test_cli_exact_runtime_window_approval.py` replace a Rust callee or
closure, change a source digest or call kind, edit an unrelated dependency, and replace a Dart
isolate call argument. The outside-script checks replace a write value and add a same-line write.
They also contrast a measured write with a computed property name and an unmeasured operation.
