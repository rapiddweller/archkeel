# AD-4421: Retain limitations as non-verdict evidence

**Status.** Owner decision. The architect approved all 11 contract changes listed below in the review of #2871, on 17 December 2026. The entries keep `decided_by: "agent"`.

## Decision

Architect decision of 17 December 2026: keep what a producer could not state as evidence.
One record type serves all collectors. It replaces counts and truncated lists.

1. `facts/src/limitation.rs` defines `Limitation`: producer version, cause, reason, optional code,
   file, line, column and evidence ids. `Cause` is a closed vocabulary for each producer.
   TypeScript is the first producer (`TypescriptCause`).
2. Verification uses Facts, Admission, Model and Report. Discovery publishes admitted records
   directly in the core frame. Admission checks the shape only: a reason,
   a producer version, a line with a file, known evidence ids. It grants no trust.
   `Facts.limitations` is live only. A wire reply carries none.
3. Eval must not read limitations. The rule `NATIVE-EVAL-NO-LIMITATIONS` fails when Eval names
   the module. A limitation is not a coverage gap, so it holds no rule and changes no verdict.
4. The TypeScript collector keeps each declaration gap with its place. It keeps every compiler
   diagnostic with its code and place. The premise text derives from the retained list.
   The count map of `state_premise` and the top-five cut of the diagnostics are deleted.
5. The frame carries `limitations`. The Explorer snapshot already stores the whole frame. The query
   `limitations` pages it from the stored frame (HTTP route and MCP tool). Each page is bounded
   (1..100 rows, a byte budget) and states `total`, `shown`, `truncated` and `next_cursor`. A
   snapshot without a frame answers `frame: false`: that proves no absence. The reason is marked
   untrusted text. Studio lists the page in the Explore inspector with "Show more".
   A code index stores no frame. Studio reports that the list is unavailable.
   An older frame, a failed project or a producer that does not record prevents proof of absence.
   Known records remain visible. `test_discovery_limits_through_the_snapshot` checks this path.

## Why a new record

AD-3420 item 9: a coverage gap is a window. It holds rules that do not read declarations.
`GapEffect::Symbols` holds rules that read module code. No existing record states reach without
changing a verdict.

## Counter-examples

- Two gaps with the same cause at two places stay two records.
- An import-only rule gives the same result with and without a declaration limitation.
- A declaration rule that needs the fact stays UNKNOWN. That path is unchanged.
- Removing all limitations never strengthens a result. Eval does not read them.

## Architect confirmation

The architect confirmed these grants on 17 December 2026. Each rationale that carries a rationale field says so. All stay `decided_by: "agent"`:

- Rule `NATIVE-EVAL-NO-LIMITATIONS` (root contract).
- `native-facts` types `Limitation`, `Cause`, `TypescriptCause`; field `Facts.limitations`.
- `native-admission` uses `Limitation` and `Cause.producer`; `native-model` types `Limitation`.
- `native-report` uses `Model.limitations`; `native-model` operation `limitations`.
- `native-typescript-collector` uses `Limitation`, `Cause`, `TypescriptCause`.
- `shell-verification` provides `history.read_limitations`; `shell-query` requires it.
- Studio `api` provides `fetchLimitations` and the type `Limitation`.

For #2892, the architect also approved `native-core` reading `Facts.limitations` for Discovery.
This permission does not extend to Eval.

## Deleted

- `state_premise` count map over declaration gaps and the top-five diagnostics list.
- The `diagnostics: BTreeMap<String, usize>` of the TypeScript provider.
- The `&'static str` cause of `DeclarationGap`.
