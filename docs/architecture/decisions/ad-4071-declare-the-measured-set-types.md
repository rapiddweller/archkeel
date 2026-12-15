# AD-4071 Declare the measured set types

The owner approved seven corrections that the set comparison in AD-4068
identified. FACTS declares the indirect kinds and operations as sets.
Model declares the import state as a set of text. Snapshot problems and
contract provenance paths are sets of text. Both Report operations use
the same map from text to a set of links.

These are declaration changes only. The error type of `render_ruling`
requires a separate decision. The sets do not establish its conformance.
