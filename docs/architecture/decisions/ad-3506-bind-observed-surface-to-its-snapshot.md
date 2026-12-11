# AD-3506: Bind observed surface to its snapshot

**Status.** Proposed.

The observed surface reads children from the snapshot that supplied its selected
item. A reply with a missing or different snapshot cannot populate that surface.
Other children callers may keep the existing unbound read.
