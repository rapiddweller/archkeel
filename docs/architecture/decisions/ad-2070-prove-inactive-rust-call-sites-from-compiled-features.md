# AD-2070: Prove inactive Rust call sites from compiled features

Status: accepted. Amends AD-1185.

## Decision

An unread call does not prove that the build omitted it. Bind a written `cfg` region to
the feature flags of each verified production unit that reads the source file. Treat a
call as inactive only when every such unit excludes its region. An unread file or an
unproved condition keeps the call open.

The syntax scan reads the region spans. The collector calls `type_reach:bind_inactive_calls`
to check those regions against the verified production feature flags.

Use the proof for top-level functions and their directly annotated `let`, method-call
and block statements in ordinary files. Read only `test`, Cargo features, `all`, `any`
and `not`. A rewriting attribute before `cfg` blocks the proof. A rewriting attribute
on the function blocks proof for its statements.

Require at least one production call record. Each active build must have one
production unit that reads the file. The call records must name the same callee
outside the workspace and must leave no open argument. Test records can veto the proof.

## Why

The compiler can read a file in all builds while compiling a call in only one feature.
The old check requires a call record even in a build that removes the statement. A
missing record alone can also mean that the compiler cannot resolve the call.

## Limit and checks

The selected workspace edge still needs a record in every configuration. The graph
does not yet encode the settings of an edge, so two edges from mutually exclusive
builds could otherwise form a false cycle.

Tests check an active standard-library call and a same-named workspace call that runs
in the active build. They keep unread units, a conflicting test record, an open
callee, a different callee, a second active unit without a record, and a preceding
rewriting attribute.
