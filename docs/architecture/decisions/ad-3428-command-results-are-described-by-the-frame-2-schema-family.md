# AD-3428: Command results are described by the frame-2 schema family

**Status.** Accepted (architect decision, 2026-12-07). It retires [AD-138](ad-138-json-results-have-a-published-schema.md).

## Context

AD-138 published `command-result.schema.json` and its versioned files for the JSON result of `check`, `validate` and `report`.
ArchKeel 5.0 is a major release with no compatibility with 4.x. The core writes every result as a frame, and the
shell checks each result against a generated schema. No code reads or writes the `command-result` schemas.

## Decision

1. The result of a command is described by the schemas that the core generates. The tests check the core output against them
   (AD-596, amendment of December 2026): `archkeel-core-frame-2` for a verdict frame, `archkeel-core-refusal-1` for a
   refusal, and `archkeel-core-contract-2` for the result of `explore`.
2. The `command-result` schemas (`command-result.schema.json`, `command-result-7.0` to `command-result-13.0`) are
   removed from the repository. No `command-result` schema stays tracked.
3. A consumer of the 4.x result format finds the last published 4.x schemas in the git tag `4.0.1`
   (`schema/command-result.schema.json`, `schema/command-result-8.0.schema.json`). The versions 9.0 to 13.0 were
   never in a release tag.
4. AD-138 keeps its text as history and names this decision at its top.

## Consequences

A strict consumer of the 5.0 JSON pins the `archkeel-core-frame-2` schema of the release it reads. The rule of AD-138 that a
published schema never changes in meaning stays true for the frame-2 family inside 5.0.
