# AD-3422: Init derives a draft marker-6 contract from the Discovery snapshot

**Status.** Proposed by the Discovery Init owner (work package F1). Builds on AD-3247 and AD-3245.

**Problem.** `archkeel init` reads the folder layout only. It cannot use what Discovery measured. A person who opens
a repository has a snapshot of its source and no contract.

**Decision.** `archkeel init --from-snapshot SNAPSHOT --out FOLDER` derives marker-6 documents from a Discovery
snapshot that already exists. It collects nothing.
- Observed use is never authorization. The draft documents hold the intent skeleton only: one node for the repository
  and one for each component folder, with `TODO` responsibilities and no `decided_by`. They hold no `requires`, no
  `provides` and no operation. The Core reads no grant from them, so an import across components is a violation until a
  person writes the grant.
- The proposals live in the sidecar `.archkeel.draft.json`, a file that the Core never reads. It lists a proposed grant
  for each resolved import across two components, with its source lines, and the gaps by component and cause. It
  records the snapshot id and the identity that the snapshot states (`git_head`, `dirty`, measured digests).
- A proposed operation needs proof. The import must state a complete route (`route_complete`) that ends in one public
  function that the snapshot defines in the provider. A name match is no proof. The Rust collector states no complete
  route today (real run: none), so no operation is proposed; each name is a gap, `route_not_proven`.
- The Rust collector resolves no call across crates (measured: 3,252 of 47,202 calls resolved, none across a crate), so
  a call is no evidence. The import site is the written door.
- Ownership. A Discovery snapshot publishes no owner: every module row says `ownership: unknown`. The draft proposes
  the folders itself (the layout detector names each crate folder), and the v6 grammar owns by folder. So a module
  belongs to the deepest proposed folder that holds its file. A resolved import with no owner is a gap,
  `unowned_module`. The smallest Core change that removes this rule is one public function of the contract crate that
  answers the owner of a path for a set of folders; the Python code would then call it.
- The snapshot must be a complete Discovery snapshot of this repository, and each source file that it cites must equal
  the file now. Else init refuses by name (`SnapshotRefused`).
- Validity. `init` checks each document against the frozen grammar schema (`schema/archkeel-contract-6.schema.json`)
  with no Core, and refuses to write an invalid draft. A test keeps the wheel copy equal to the frozen file of the
  reader. The Python code that writes the documents is `_nodes`, `sidecar` and `write_draft`. The typed writer of S4
  replaces it.
- Never replace. The draft goes into `--out`. If any target file exists, nothing is written.

**Not done.** TypeScript (the data of #2491 exists; mapping it is the next slice), Dart and Python layouts; signatures
and types of a provider; a Core request that runs the derivation. Studio reads the draft with `explore --target`.

**Check.** `tests/test_init_discovery.py`: each guarantee has a valid case and a negative control. The documents are
checked without the Core; one case reads the draft with the Core.
