# AD-3422: Init drafts a marker-6 contract in two steps, from the layout and from a snapshot

**Status.** Proposed by the Discovery Init owner (work package F1). Builds on AD-3247 and AD-3245.

**Problem.** `archkeel init` reads the folder layout only. It cannot use what the Core measured. A person who opens a
repository has a snapshot of its source and no contract.

**Decision.** Two steps. Neither step collects source.
1. `archkeel init --out FOLDER [--area FOLDER]` writes the skeleton: one node for the repository and one for each crate
   folder, with `TODO` responsibilities and no `decided_by`. The documents hold no `requires`, no `provides` and no
   operation. The Core reads no grant from them, so an import across components is a violation until a person writes the
   grant. A person adopts the skeleton as the contract and runs `archkeel explore`.
2. `archkeel init --from-snapshot SNAPSHOT --out FOLDER` reads the snapshot of that run and writes the sidecar
   `.archkeel.draft.json`. The Core never reads the sidecar. It lists a proposed grant for each resolved import across two
   components, with its source lines, a proposed operation only where the snapshot proves it, and each gap by component
   and cause. It records the snapshot id and the identity that the snapshot states (`git_head`, `dirty`, part digests).

Rules:
- Observed use is never authorization. Only a person writes a grant.
- Ownership has one resolver, the Core. A Discovery snapshot has no owner (every module row says `ownership: unknown`),
  so step 2 needs the snapshot of the run under the skeleton. `init` reads each module's owner from those rows and keeps
  no ownership rule. A Discovery snapshot is refused by name. The layout detector of `init_areas` still names the crate
  folders of step 1.
- A proposed operation needs proof: the import states a complete route (`route_complete`) that ends in one public
  function that the snapshot defines in the provider. A name match is a gap, `route_not_proven`.
- The Rust collector resolves no call across crates (3,252 of 47,202 calls resolved, none across a crate). A call is no
  evidence. The import site is the written door.
- The snapshot must be a complete verification snapshot of this repository. Each source file that it cites must equal the
  file now, and no source file of a scanned language may be new since the measured commit, also in a new folder. Else init refuses by name (`SnapshotRefused`).
- Validity. Step 1 checks each document against the one frozen schema, `schema/archkeel-contract-6.schema.json`, with no
  Core, and refuses to write an invalid document. The reader freeze test reads the same file. The Python code that writes
  the grammar is `_nodes`, `write_skeleton`, `sidecar` and `write_sidecar`. The typed writer of S4 replaces it.
- Never replace. If any target file exists, nothing is written.

**Numbers (ArchKeel `native/` of commit `e9b691d76`, native tree `a1e4a72fd`; skeleton as contract; no compiler facts; not rerun on later commits).** 18 components (17 crates and the repository
node). The Core reads the skeleton as 18 components, 0 requires, 0 holds. The sidecar has 47 proposed grants, 103 proposed
operations and 879 gaps (878 `route_not_proven`, 1 `no_source_evidence` for the repository node). Core to Eval: 1 proposed
grant (16 source lines), 0 proven operations. 103 operations are proven for other pairs, where the collector states a
complete route.

**Not done.** TypeScript (the data of #2491 exists; mapping it is the next slice), Dart and Python layouts; signatures
and types of a provider; a Core request that runs the derivation. Studio reads the skeleton with `explore --target`.

**Check.** `tests/test_init_discovery.py`: each guarantee has a valid case and a negative control. The documents are
checked without the Core. Two cases use the Core: it reads the skeleton, and a real run with the skeleton as contract and
one rule that a person decides gives a violation for the import, with and without the sidecar.

## Amendment, 25 December 2026: one draft from measured folders for init, MCP and Studio

**Problem.** Step 1 read manifests only. It refused TypeScript, Dart and one Rust crate, and it named the wrong cause for
Java and Kotlin. An open MCP or Studio session had no draft at all.

**Decision.** `explorer.draft` owns the draft. `archkeel init`, the MCP tool `contract_draft` and the Studio control
**Draft a contract** use the same writer. MCP and Studio always plan from the measured folders. `init` does so only when
the manifests name no components. The two planners can give different components.
- The components are folders of the measured modules without the test files. Two or more packages with an own manifest are
  the components. Else the plan follows the one folder that holds everything until the tree divides. In a Python
  package it stops at the first folder with files. Files above the components stay in the root node.
- A folder is a proposal. The draft holds no `requires`, no `provides` and no `decided_by`. Each responsibility is `TODO`.
- A measured plan holds only the files that the verdict reads. With a project in the root, these are the files of that
  project without its test code. The plan names each other folder with source files, and the reason.
- MCP and Studio show the plan first and write nothing. To write, the caller sends the snapshot id of the plan. Another
  snapshot is refused, because it can give another plan. A change of the project after the scan is refused too.
- A failed draft removes the files that it wrote. It keeps and names a file whose content is not the content that it
  wrote, because another program changed it.
- `init` keeps the manifest layout for a Cargo workspace and a Python project, without a scan. For each other project it
  runs a Discovery scan. The earlier refusal of TypeScript, Dart and one Rust crate ends.
- The draft writes `archkeel.toml` only when the scan needs it: the Python 3.11 pin, or one scan for a build of several
  Rust, Java or Kotlin modules. Without that scan, the Core reads each module as a project of its own.

**Limits.** The manifest planner reads packaging metadata that the scan does not publish, and `--area` needs it. One planner for
all three entries needs these facts in the snapshot. Since #3277, the measured draft reads the file scope (`is_test`) that
the collector publishes. If all measured modules lack file scope, it asks to rescan. Individual modules with no scope stay out of the draft. A draft does not name dependencies. Step 2 still needs `archkeel init --from-snapshot`. A Java or Kotlin file outside
the folder of its package gives no scan entry, so a build of several modules then has no verdict, with the reason.

**Counter-examples.** `tests/test_contract_draft.py`: a plan without confirmation, a wrong snapshot id, an existing contract, a
refused writer, a file that the user changed during a failed draft, a source change after the plan, a second project beside
the root project, two Python packages below 3.11, a test folder, and a draft that must not rename a module.
