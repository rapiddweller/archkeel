# AD-3503: Distinguish Python hazards within a statement

**Status.** Proposed.

A Python statement can contain several observed hazards. The collector hashes the
normalized statement once and binds each witness to its observed hazard kind,
name, and optional written binding. This keeps distinct imports and deny-list
literals distinguishable with no source positions in the anchor. Equal hazards
in copied statements remain ambiguous.

Previous exact Python hazard anchors need fresh evidence and review. Writer
witnesses use a different form and keep their identities. No authorization
transfers from an old witness. The collector controls cover distinct siblings
and identical copies.
