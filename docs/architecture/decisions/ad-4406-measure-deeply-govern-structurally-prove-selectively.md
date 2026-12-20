# AD-4406: Measure deeply, govern structurally, prove selectively

**Status.** Owner decision. Alexander Kell, 17 December 2026. Refines
[AD-4107](ad-4107-govern-structural-boundaries.md). Supersedes the analyzer-extension gate wording
(the "Cost boundary" paragraph of AD-4107, and the matching steps in `AGENTS.md` and `CONTRIBUTING.md`)
where that wording requires a binding rule before collector work.
Amended by [AD-4454](ad-4454-budget-evidence-collection-by-consumer-and-cost.md).

**Decision.** The contract defines what we govern. It does not define the limits of what we can observe.

ArchKeel understands implementations, shows structure and relationships, and verifies explicit
architecture commitments. Governance is one use of the evidence. Studio, MCP, Discovery and
impact analysis are other, independent uses of the same evidence.

## Separation

| Owner | Duty |
|---|---|
| Collector | Extract evidence. |
| Facts | Hold observed evidence with provenance. |
| Admission | Validate and admit evidence. |
| Model | Derive identities, ownership and relationships. |
| Contract | State intent and explicit rules. |
| Eval | Apply the rules to the evidence. |
| Report | Publish decisions, findings and limits. |
| Studio, MCP, CLI | Present. |

## Collector and Eval

A collector extracts all useful evidence that its technology can reasonably supply. It does this
whether or not a rule uses the evidence. A missing rule is not a reason to discard evidence.
Exploration, visualization, impact analysis, discovery or quality analysis can justify a new capability.

A collector:

1. Uses established parsers, compilers and language resolution.
2. Keeps provenance, locations and available detail.
3. States uncertainty explicitly.
4. Does not parse or resolve the same input twice.
5. Supports incremental reuse. Expensive optional analysis is selectable.
6. Holds no policy, threshold or verdict. A changed rule must not need recollection.

Eval owns rule applicability, scope, counting units, aggregation, thresholds, interface and
dependency decisions, the coverage each decision needs, and verdicts. It asks only for the precision
that the decision needs.

## Six categories

Never mix these: observation, measurement, evidence gap, engineering warning, architecture
violation, UNKNOWN. UNKNOWN means a binding decision lacks the evidence to decide.
Evidence completeness and architecture conformity are independent. Missing evidence never gives a
PASS. An observation never creates an obligation.

## Before extending language analysis

| Class | Question | Action |
|---|---|---|
| A. Evidence acquisition | Is the evidence useful and not yet available? Can the compiler or parser give it? Is the cost proportionate and the uncertainty honest? | Improve the collector. No rule is needed. |
| B. Architectural evaluation | Which rule, boundary and counting unit? Which fact is missing? Can it change the verdict? | If the evidence exists, implement in Eval. If not, return to A. |
| C. Semantic completeness | The goal is to remove every unresolved reference, resolve every runtime target, or copy compiler work by heuristics. | Stop and challenge. |

**Hydra stop rule.** An edge case that keeps creating new edge cases stops work after two failed
approaches. Then:

1. Restate the requirement.
2. Name the decision that benefits.
3. Evaluate established tools.
4. Decide if an explicit limit is acceptable.
5. Compare maintenance cost and benefit.
6. Record the limit and the recommended decision.

Sunk cost is never a reason to continue. An unresolved dynamic relationship is a legitimate
observation about evidence limits. It is not a defect or a task by itself.

## Languages

1. Extraction stays in the collector of that language.
2. Equivalent facts use shared evidence contracts. Language-specific detail stays where
   normalization would lose meaning.
3. Common evaluation stays language independent. Language-specific evaluation exists only where
   the decision semantics differ. Never copy the evaluation engine for each language.
4. Keep unsupported capability, incomplete collection and proven absence as separate states.

## Amendments to earlier decisions

1. **[AD-3426](ad-3426-one-path-for-the-compiler-evidence-of-a-rust-scan.md).** Operator permission
   and the requested analysis decide which compiler evidence a Rust scan collects. Rule edits
   preserve that selection. Eval determines which decisions need the missing evidence.
   If verification cannot run the compiler, indirect call coverage is partial.
   No compiler provenance or elapsed time is available. Discovery and Code scans
   without a compiler request keep the inventory absent.
2. **[AD-4107](ad-4107-govern-structural-boundaries.md), "Cost boundary".** Refined, not removed. Cost
   still limits language analysis: the A/B/C classification and the Hydra stop rule apply. A binding
   rule is needed only for Eval work (class B), not for evidence acquisition (class A). Do not fix the
   measured application to suit the analyzer.
3. **[AD-2714](ad-2714-prove-python-alias-operands-after-indexing.md).** An exact alias grant proves
   the written binding only. It does not prove the target behind the alias.

Existing contract commitments and build permissions do not change.

## Examples

- **A.** 150 call sites against a maximum of 100 give FAIL. No target resolution is needed.
- **B.** Access to a private implementation gives FAIL when it is established. An unknown target
  that can change the decision gives UNKNOWN.
- **C.** The collector records string-literal comparisons. The contract decides whether they are
  permitted, measured, a warning, prohibited, scoped or excepted.

**Rule of thumb.** Collect what the tools reasonably supply. Keep what is known, inferred and
unresolved. Evaluate what the contract needs. Prove only what the decision needs. Never pursue
semantic completeness as a goal.
