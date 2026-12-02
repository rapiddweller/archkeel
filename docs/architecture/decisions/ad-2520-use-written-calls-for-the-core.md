# AD-2520: Use written calls for the core

Status: accepted. Decided by the owner, 2026-12-03.

Use direct calls for the gap constructors, the scope and hygiene predicates, and the rule parsers.
One mapping generates both rule parser dispatch and the ordered catalogue.

In an unwind build, a collector thread panic gives the existing collector refusal kind with fixed
text. Drop the payload without reading it. The shipping profile still aborts on a Rust panic
([AD-317](ad-317-a-platform-wheel-carries-the-native-typescript-collector.md)).

Do not approve the function-pointer sites or the payload reads. The first four have written
targets, and the payload text serves no release behavior. Unbound callbacks elsewhere stay windows.

The gap wire, gap scope, contract, and interface tests check the direct calls. The catalogue
drift check pins its order. The collector tests check the refusal kind and payload drop.
