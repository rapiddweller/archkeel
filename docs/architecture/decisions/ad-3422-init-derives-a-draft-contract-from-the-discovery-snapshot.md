# AD-3422: Init derives a draft marker-6 contract from the Discovery snapshot

**Status.** Proposed by the Discovery Init owner (work package F1). Builds on AD-3247 and AD-3245.

**Problem.** `archkeel init` reads the folder layout only. It cannot use what Discovery measured. A person who opens
a repository has a snapshot of its source and no contract that says which component may call which.

**Decision.** `archkeel init --from-snapshot SNAPSHOT --out FOLDER` derives marker-6 documents from a Discovery
snapshot that already exists. It collects nothing.
- Where it lives. A Python module, `init_discovery`, reads the Shared Query rows (`element`, `relation`). The snapshot
  is a Python-side store: the Core does not hold it. The marker-6 types are `pub(crate)` and read-only, and the shared
  Writer (S4) will own their writing. A Rust function would copy the facts into a second place. So the draft is plain
  JSON, and the Core contract operation (the marker-6 reader) is the check that it is valid.
- Boundaries. The layout detector of `init` names each component, its folder and its packages. A module belongs to the
  one component that claims its name. No claim, or two claims, leave the module without an owner.
- Grants are proposals. The evidence is the import site that the collector resolves: it is the written door. The
  Rust collector resolves no call across crates (measured: 3,252 of 47,202 calls resolved, none across a crate), so a
  call is no evidence. An import from one component into another gives a `requires` entry. The name that it imports
  gives an operation of the provider only when exactly one public function of the provider has that name and the
  re-export chain does not end in another component; the collector does not prove the route (`route_complete` is
  false). Any other name is a gap. A dependency with no operation is a type-only grant (`through: []`). Every rationale and every responsibility is `TODO`, the word the
  report shows as open. No `decided_by` is set. The sidecar `.archkeel.draft.json` lists each grant and operation as
  `proposed`, with its call sites and the snapshot identity. The sidecar is not part of the contract grammar.
- Signatures. A signature is written only when every type is a proven scalar. Any other type is a gap, not a guess.
- Gaps. A component with no module in the snapshot, an unresolved call, a use of a member that is not a public
  function, and an unproven type are each named in the sidecar. The draft states no intent for them.
- Never replace. The draft goes into `--out`. If any target file exists, nothing is written.

**Not done.** TypeScript (waits for the published facts of #2491), Dart and Python layouts; methods and types of a
provider; the check that the snapshot still matches the tree; a Core request that runs the derivation. Studio reads
the draft with `explore --target`. A written signature is a Core hold until S8.

**Check.** `tests/test_init_discovery.py`: each guarantee has a valid case and a negative control. One case reads the
draft with the built Core.
