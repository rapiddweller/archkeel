# AD-2040: Bind conditional Rust sources to compiled artifacts

**Status.** Accepted.

**Decision.** Record the root and direct child modules of each production Cargo unit after
expansion. Match a conditional source to its target root, module name and body file.
Require a match in at least one verified production configuration.
Publish `bind_artifact_source` so the collection can pass the written source to the facts owner.

If another configuration reads the same target root, it can exclude that source.
The compiled root must lack that module name, and no production unit must read that file.
The reach filter skips `NoFacts` for that source in that configuration.
It still checks each configuration that includes the source, such as a `harness` build.

**Reason.** A missing source body does not always mean that the compiler missed code.
A conditional module can be absent from a read artifact and present in another artifact.

**Rejected.** Do not infer absence from a missing fact, a `cfg` expression, or a file name.
Another production unit can read the file. A build script can supply a module with the same name.

**Limit.** This proof applies to conditional files directly below a Cargo target root and to
scans that exclude test sources. It covers the verified build matrix. An unread target or a
missing receipt proves nothing. `NoImpl` keeps its own verdict.

**Checked by.** `test_collector_false_pass_rust_bin_reach.py` runs a feature-only dispatch, a
file that both test and production targets include, and a module that a build script supplies.
The control has no path to the implementation in its active build.
