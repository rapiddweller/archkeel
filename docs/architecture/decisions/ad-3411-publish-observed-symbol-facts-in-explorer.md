# AD-3411: Publish observed symbol facts in Explorer

Discovery must support architecture analysis before a contract defines an
interface. The observed public surface shows written visibility, classifiers
and operations where the collector can read them. A designed interface remains
a contract declaration.

The Explorer Publisher copies `visibility_detail`, `class_kind`, `enum_members`
and `returns_shape` from admitted symbol facts. It copies `reexport_chain`,
`route_complete`, `published_as` and `binding` from admitted import facts.
An absent field stays absent. A supplied empty list or `false` stays unchanged.
Shared Query passes the JSON row bodies to Studio. The client checks the closed
FACTS type-shape variants at the HTTP boundary.

The SQLite layout and core-frame protocol number stay the same. The generated
frame schema admits the optional keys. The snapshot key includes the core
binary digest, so a new binary publishes a new snapshot without a migration.

We reject a projection based on contract `public` selectors because Discovery
can run without a designed interface. We also reject a second resolver or a
join by name. Written visibility does not prove crate-wide reachability.
The Publisher cannot supply Rust type shapes or definition links that the
collector does not emit.

`native/report/src/explorer_tests.rs` checks the projection and omission.
`tests/test_explorer_map_scope.py` checks the snapshot and Shared Query.
`tests/test_explorer_client_boundaries.py` checks the client boundary.
