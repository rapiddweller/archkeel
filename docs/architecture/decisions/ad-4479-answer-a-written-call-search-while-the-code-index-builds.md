# AD-4479 Return written calls, target not checked, while the code index builds

**Status.** Accepted. The owner approved the behavior on 26 December 2026.
Amends the call search in [AD-4463](ad-4463-answer-a-definition-search-while-the-code-index-builds.md).

## Reason

On Linux with two CPUs, the owner measured a first project scan at about 4 s on ArchKeel and 12 s on
SQLAlchemy. The first call searches answered at 47 s and 58 s. The project scan already holds written calls.

## Decision

- `code_search(scope="calls", answer="first")` can return written calls, target not checked, from the
  current project scan store. It uses the definition search's input check, store lease and background
  Code build.
- Each early row keeps its written expression, enclosing definition and evidence location. The
  `callee` and `resolution` fields are null and `reason` is `Target not checked.` More calls can
  follow when the code index is ready, including calls in tests. Use `answer="complete"` for
  checked callers.
- The state is `building`, with no snapshot or total. A known query limit gives `truncated: true`.
  Otherwise it is null. A cursor continues the first page at its recorded freshness.
- A new search checks the inputs again. A miss waits for Code, as does `answer="complete"`.
  A fresh Code index gives the complete answer. A project with no written calls in Base still waits.
- `call_paths` uses the complete index. Studio's `/api/v1/callers` still polls `callers` for the
  complete index. Neither uses the early search rows.

## Store choice

The archived `159c4d5c5` stores have the same clean Git revision `710deddb6` and the same 774 Python
`source_call` rows by evidence tuple. The evidence keys differ. Verification holds 127 source files
and 4,714 written call rows. Discovery holds 1,043 source files and 72,188 written call rows, across
the root Python part and two Rust parts. Both find 16 written hits for `locate_core`. Those hits do
not prove that Verification covers Discovery. The default server keeps Verification for its
contract scope and uses Discovery for code search. Core includes the collection mode, normalized
part policies and source inventory in the evidence identity.

## Limits and checks

The written name can match calls on unrelated types. Code can add, supersede or check the rows.
A miss in Base cannot show absence. Reject treating Verification as Discovery or adding a resolver,
table or cache for the early answer.

No contract entry changes. The path uses these existing `requires` entries:

- `shell-mcp` → `shell-code`: `analysis.open_code_tools` (`decided_by: agent`).
- `shell-code` → `shell-publish`: `prepare.probe_identity`, `prepare.current_store` and
  `prepare.store_selection` (`decided_by: architect`).
- `shell-code` → `shell-snapshot`: `snapshots.open_snapshot` and `snapshots.open_code_store`
  (`decided_by: agent`).
- `shell-code` → `shell-source`: `inspection.read_calls` and `CallQuery` (`decided_by: agent`).

`tests/test_mcp_provisional_calls.py` checks early written calls, target not checked, and complete
answers. It covers edits, test-only calls, same-named methods, the query limit and Kotlin's
Code-only calls. Existing definition and input check tests cover the shared build and freshness path.
