# AD-3036: An unseen pair end holds only readers

Status: accepted. Applies the owner rule in [AD-2260](ad-2260-doors-and-windows-the-one-model.md).

An unobserved endpoint can leave edge readers without evidence. It does not change `root_layout`.
For `complete_assignment`, keep a source-resolution pair only if an unseen endpoint falls within its scope and has no unique owner.
An execution-only pair does not supply evidence of a missing source file.

Keep the pair in run coverage and keep the window in the inventory.
For mounted contracts, [AD-385](ad-385-the-core-decides-the-rules-of-a-contract-tree-with-one-model-per-mount.md)
still keeps the aggregate in run coverage. Each rule reads its own scope.
Model tests unseen names against the mount's source packages and exact modules.
Use that same test for an excluded file. The observed domain cannot establish membership for an unseen name.
The tests distinguish a typed execution gap from a source-resolution gap and check the rule holds for each.
