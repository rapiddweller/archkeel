Derived keys stored in any example file: **0**. Type names declared in two components of one tree: **0**.

Eval, root exports (rustdoc, a2deb2e0b) against the example: functions exported 10, provided 8; types exported 35, provided (current) 35.

| Class | Items | Report |
|---|---|---|
| function exported, **not provided** | `evaluate`, `evaluate_tree` | **observed, unauthorized**: listed as an unprovided export; a use of it is a violation (`PrivateImport`) |
| operation provided, **not exported** | – | a claim without a symbol: FAIL if built (SM14, S7), UNKNOWN if the collector has no export evidence, allowed only with `lifecycle: planned` |
| type exported, **not provided** | `ScopeComplete`, `Verdict` | observed, unauthorized |
| type provided, **not exported** at the crate root | `HygieneRows`, `UnusedItem` | a claim without a root symbol: reported (the type may be reachable only through another item) |
