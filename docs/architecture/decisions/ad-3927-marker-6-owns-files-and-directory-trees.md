# AD-3927: Marker 6 owns files and directory trees

Amends AD-3405 (Ownership O4).

Publishing a module grants a port. A scan selects evidence. Neither defines an owner.

Use `owns` on a root or child node. Each entry is a literal path from the repository
root to a file or directory tree. No glob or language-specific name conversion applies.

The owner amended this decision on 27 December 2026 (#3234). Each code folder has at most
one `.archkeel.json`. A child contract can own its own folder and paths below it (SM22).
For example, `io/.archkeel.json` can list `"owns": ["io/clients", "io/source_scope.py"]`.
Use two folders if two owners need separate contracts. The root can own any path in the repository.
This keeps the contract visible beside the code. The folder structure also gives each child
contract the correct parent.

Without `owns`, the deepest directory owns its remaining files. With `owns`,
the list replaces that default. An empty list owns nothing. A parent cannot
take unlisted files below a restricted node. An explicit path can narrow an
implicit directory. Reject equal or nested explicit paths and explicit paths
that include an implicit component directory at load time (SM21).

Model uses the collected files to derive exact modules. Eval checks each path
for evidence. A missing path cannot prove coverage. An unowned nonblank module
fails `complete_assignment` in scope.

`shape_tests` checks placement and overlap refusals. The CLI refusal test checks exit 2
and the message. `rule_kind_tests` checks exact grants, forbidden crossings, cycles,
disjoint paths and missing ownership or evidence.
