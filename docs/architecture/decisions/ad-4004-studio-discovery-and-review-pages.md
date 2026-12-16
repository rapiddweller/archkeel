# AD-4004: Keep project scope and review evidence with their owners

2026-12-15. Extends AD-3999 and AD-4003. Related to #2761, #2777, #2784, #2789 and #2793.

## Decision

Collect assigns additional test files to the nearest discovered project in the source path.
A producer still decides which files are tests. Explicit production roots remain unchanged.
A real overlap still leaves a project gap. Core does not inspect language-specific file names.
The shared Discovery coverage summary shows skipped projects first, then collection failures.
It includes at most five reasons and a count of the rest. The frame retains the diagnostics.

Explorer derives the Atlas and the ranking from the measurements in the snapshot. It uses no
file extension to infer a language. Each Studio or MCP session keeps at most four snapshot
generations. Each generation keeps the Atlas, up to four rankings and the verification
projection on demand. Discovery skips the verification projection for Atlas. A page copies
only the rows it returns, resolves their locations and checks freshness for that request.
A rescan publishes an immutable file. A replacement under the same name invalidates the
cache. The cursor also binds the stored revision, source and contract to the selected filters.
A client must restart paging after an upgrade that changes the cursor scope.

Studio opens search when the first map supplies its snapshot. A finding carries the snapshot
that produced it even while the summary request is pending. The client rejects a stale
selection. Each review view has a specific row type. Without component ownership, component
measurements are unavailable. Module coupling remains visible. Discovery has no verdict.

## Checks and limits

- A parent with its own tests must not claim the tests of an independent child project.
  A TypeScript project with an unknown option retains TS5023 in the shared overview.
- Replace a two-file snapshot with another under the same name. The old cursor must fail.
  Change a returned row and page again. The ranking must remain intact.
- A failed or delayed summary does not remove a current selection. A rescan invalidates it.
- Reuse saves repeated projection work. It does not reduce collection cost or guarantee
  constant memory per generation. Large repositories still need separate scan measurements.
