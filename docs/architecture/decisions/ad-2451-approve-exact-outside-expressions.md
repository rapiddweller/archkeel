# AD-2451: Approve measured runtime operations

A runtime approval names the kind, path, caller and typed operation. It also states the number
of sites that share that key. The collector keeps one window for each site.

For a group witness, an added identical operation changes the count and reopens the group.
Two approvals for one key are a contract error.

An in-scope Python import-system window states a token-normalized operation and statement.
Outside import-system sites remain coverage gaps under AD-2426.

A Python module writer uses its exact site ID from AD-2471. Its witness also states the
token-normalized statement and the affected modules. A writer approval accepts one site.

TypeScript outside-script approval
requires the sorted names of the globals written by the script. It stays open when that evidence
is absent.

The approval fields on `trojan_horse_reach` are retired. The contract loader refuses them and
points to `window_patterns`. A reach declaration without approval fields remains a reach
declaration. A window kind without a typed witness remains open; it cannot yet be migrated.
For a dynamic import, Python or TypeScript runtime operation, Dart mirror or isolate operation,
or Rust dispatch, each member approves exactly one operation. It names its path and caller.
Its typed witness records the content anchor at the position and the digest of the expression.
The position distinguishes identical operations in the same file. Moving a site can require a new
approval. The loader refuses legacy digest and Rust signature witnesses, and rejects a count other
than one for these kinds. The frame states the `window_kind` and `runtime_site` before approval.

A Rust approval uses the expression that rustc observed. It does not claim to know the target.
A changed expression at the same site reopens the window. An unlocated expression keeps a
coverage gap. An approval cannot close that gap.

Python records inspected outside sources as resolution inputs. These files supply evidence without
becoming selected modules. Their operations use exact witnesses without a selected writer module.

The CLI checks in `tests/test_cli_exact_runtime_window_approval.py` exercise each kind. They check
changed operations, two sites on one line, and an independent coverage gap.
