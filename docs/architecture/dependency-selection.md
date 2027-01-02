# Shared dependency selection

Use the [rule catalog](../rules.md#ownership-and-dependency-decisions) for selector
semantics. The [Contract types](../../src/engine/contract/src/model.rs) distinguish
selectors, match modes and target kinds. The [dependency grammar](../../src/engine/contract/src/dependency.rs)
reads them. A dependency rule selects what to check. A [consumer grant](../../src/engine/contract/src/grammar/grants.rs)
selects an interface or operation. They are different inputs to Eval.
