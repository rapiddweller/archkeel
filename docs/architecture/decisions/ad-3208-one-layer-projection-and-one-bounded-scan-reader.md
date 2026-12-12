# AD-3208 One layer projection and one bounded scan reader

**Decision.** A Target and a Verification share one layer projection. `explorer_layers.py`
reads the typed layer orders of the artifact. A Target stores them in `declared_layers` for
its one root component. A Verification stores them in the frame topology for a part or for the
system. The same module resolves the order of a scope, builds the layer group and gives the
rank. A scope with two different orders gets no rank and does not inherit an ancestor order.
Studio never invents a rank.

The part and layer views, the component view, the boundary stubs and the Target map call the
same functions. A declared layer that no component uses shows only in the structure tree. The
map shows the layers that components use.

The Verification and Discovery scan read uses the reader that the Target read already uses.
`exchange` reads in chunks and stops a writer that passes the limit. The scan limit is 512 MiB.
The bounded reader processes available bytes without waiting for a full chunk or for EOF.
The largest measured frame is 73 MB: the Explorer scan of this repository. The limit is seven
times that value. A frame that large would not fit the shell heap in any case. A Target keeps
its own, smaller limit for a contract result.

**What differs by meaning.** The source of the orders: declared intent in a Target, the measured
frame in a Verification. A Target never shows a measured count. Both rules stay in the callers.

**Rejected.** One limit for both artifacts: a contract result is small and a smaller limit is
a better guard. A reader that pre-allocates the limit: it commits memory that no scan uses.

**Tests.** `tests/test_explorer_map.py` (a Target and a Verification, ranks and conflict),
`tests/test_explorer_target_real.py` (the real Core), `tests/test_cli_core_heartbeat.py`
(an 80 MB frame passes; the bound reaches the Verification call).
