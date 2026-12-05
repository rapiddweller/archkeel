# AD-2451: Approve measured runtime operations

A runtime approval names the kind, path, caller and typed operation. It also states the number
of sites that share that key. This count must be one under
[AD-2639](ad-2639-bind-window-approvals-to-the-observed-operation.md).
Two approvals for one key are a contract error.

An in-scope Python import-system window binds its anchor and token-normalized operation.
Outside import-system sites remain coverage gaps under AD-2426.

A Python module writer uses its operation anchor. Its witness also states the
token-normalized statement and the affected modules. A writer approval accepts one site.

Each TypeScript outside-script approval binds the anchor and text of one write.

The approval fields on `trojan_horse_reach` are retired. The contract loader refuses them and
points to `window_patterns`. A reach declaration without approval fields remains a reach
declaration. A missing operation witness leaves a coverage gap.
For a dynamic import, Python or TypeScript runtime operation, Dart mirror or isolate operation,
or Rust dispatch, each member approves exactly one operation. It names its path and caller.
Its typed witness records the operation anchor and the digest of the evidence.
The ordinal in the anchor distinguishes identical operations within an item under
[AD-2648](ad-2648-window-approvals-follow-the-operation-not-the-line.md).
The loader refuses legacy digest and Rust signature witnesses, and rejects a count other
than one for these kinds. The frame states the `window_kind` and `runtime_site` before approval.

A Rust approval uses the expression and call facts that rustc observed. It does not claim to know
the target. A changed expression or call fact reopens the window. An unlocated expression keeps a
coverage gap. An approval cannot close that gap.

Python records inspected outside sources as resolution inputs. These files supply evidence without
becoming selected modules. Their operations use exact witnesses without a selected writer module.

The CLI checks in `tests/test_cli_exact_runtime_window_approval.py` exercise each kind. They check
changed operations, two sites on one line, and an independent coverage gap.
