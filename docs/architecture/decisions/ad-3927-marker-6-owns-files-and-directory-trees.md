# AD-3927: Marker 6 owns files and directory trees

Amends AD-3405 (Ownership O4).

DATAMIMIC CE needs different owners for sibling files. One component can also
own a directory and a file outside it. Moving code changes the system under test.
Publishing a module grants a port. A scan selects evidence. Neither defines an owner.

Use `owns` on a root or child node. Each entry is a literal repository-relative
file or directory tree, for example `"owns": ["io/clients", "io/source_scope.py"]`.
Use separate nodes for `errors/base.py` and `errors/codes.py`. The nodes can live
outside the source tree. No glob or language-specific name conversion applies.

Without `owns`, the deepest directory owns its remaining files. With `owns`,
the list replaces that default. An empty list owns nothing. A parent cannot
take unlisted files below a restricted node. An explicit path can narrow an
implicit directory. Reject equal or nested explicit paths and explicit paths
that include an implicit component directory at load time (SM21).

Model uses the collected files to derive exact modules. Eval checks each path
for evidence. A missing path cannot prove coverage. An unowned nonblank module
fails `complete_assignment` in scope.

`node6_shape_tests` checks refusals. `rule_kind_tests` checks exact grants,
forbidden crossings, cycles, disjoint paths and missing ownership or evidence.
