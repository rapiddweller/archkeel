# Architecture rules

> **State of `main`.** The contract format on this page is current. The Rust core decides each rule
> ([AD-432](architecture/decisions/ad-432-the-rust-core-is-the-only-decision-path.md)). A rule kind without a port in the core is UNKNOWN with the gap
> `rule_kind_not_ported`, never PASS. The violation baseline is retired ([reference](reference.md#baselines)).
> The core line refuses amendments and `check`.

Choose policy from observable evidence. Use the [contract schema](../schema/archkeel-contract-6.schema.json)
for field values and the catalog for rule availability.
[Known limits](known-limits.md) define what a scan cannot prove.

A rule kind is a check ArchKeel can decide. A contract rule selects a kind and its parameters,
and gives it a project-chosen ID. For example, `NO-OPAQUE-ANNOTATIONS` can select
`forbidden_construct` with `any_annotation`. Some kinds are Python-only.
Built-in rules run in every frame. See [doors and windows](../README.md#doors-and-windows)
for their verdicts and the limits on window approvals.

Every written rule accepts an optional `effect`:

- `enforce` (the default) includes the rule in the run verdict.
- `warn` checks the same evidence. It publishes violations and coverage holds as
  engineering observations. They do not change the exit code.
- `measure` publishes every reading and its coverage. Only `limit` accepts it.

An observation cannot prove conformity. A run with only observations has no binding
rule and stays UNKNOWN. The automatic Python construct checks use `warn` under
`structural` and `static_structure`. They use `enforce` when the root omits the mode.
See [AD-92645](architecture/decisions/ad-92645-rule-effects.md).

## Class A: deterministic rules

A PASS of a structural rule states: in the scanned source files, no written import, call or type use
breaks the rule. It does not state what a browser, a library or the program loads or changes at run
time. It does not cover an implicit call that has no written name. See
[AD-4107](architecture/decisions/ad-4107-govern-structural-boundaries.md#amendment-what-a-pass-states).

PASS requires applicable subjects, complete relevant coverage and sufficient evidence.
`interface_boundary` and `complete_requires` also need unique ownership.
Known violations remain FAIL beside UNKNOWNs. No finding alone proves conformance.
Unsupported capabilities cannot PASS.
`complete_requires` may retain complete scoped proof beside unrelated source gaps;
global coverage and cycle closure stay incomplete. See
[AD-227](architecture/decisions/ad-227-scoped-dependency-proof.md).

Run `archkeel rules --json` for the catalog or `archkeel rules` for a short list.
The Explorer MCP tool `rule_catalog` returns the same catalog. The `rules` tool reports verdicts
from the open snapshot.

- **Decided** means the profile admits the rule kind. The limits on contract
  declarations and the parser requirements still apply.
- **Without target symbol** means the profile refuses a rule that sets `target_symbol` to a name.
- **Compiler facts required** means that a PASS needs compiler facts. Without them the rule stays UNKNOWN.
  For Rust, a written import can still give FAIL for `sibling_isolation`, `no_component_cycles` and `complete_requires`.
  A Rust `forbidden_dependency` with `indirect` or `target_symbol` also needs compiler facts for a PASS
  ([AD-3426](architecture/decisions/ad-3426-one-path-for-the-compiler-evidence-of-a-rust-scan.md)).
- **Refused** means the profile does not admit the rule kind.
- **Windows** lists the possible links for the rule. A scan lists only windows that intersect the
  rule's read set under [AD-1800](architecture/decisions/ad-1800-rules-decide-doors-and-the-frame-lists-open-windows.md).

A rule that the profile admits still needs evidence for a verdict. Missing evidence can give UNKNOWN.
Symbol ports are symbol-level `public` entries and `requires.through` ports.
A granted type also grants the types that its projection names, transitively ([AD-4114](architecture/decisions/ad-4114-publish-a-record-projection.md)): code can name such a type, but its members stay denied.

Open window rows carry one `diagnosis` in JSON and text. The rule catalog lists these values:

- `runtime_selection`: the evidence permits selection at run time and does not prove the target.
- `unchecked_first_hop`: the record does not classify the first possible hop.

A diagnosis explains an open window. It does not change a rule verdict or a window ID.
Window counts depend on module granularity. For module reach, the unit is one window per
caller/target module pair. A module split can change the count without changing what runs.

<!-- BEGIN GENERATED RULE CATALOG -->

Regenerate this section with `uv run --locked python tools/rule_catalog.py --write`.

Every contract rule requires `decided_by`, `id`, `kind`, `provenance`, `rationale`.

Limits on contract declarations:

- **dart**: symbol ports refused, symbol uml refused.
- **java**: syntax only.
- **kotlin**: syntax only.
- **rust**: symbol uml refused, uml imports require compiler facts.

| Rule kind | Need | python | dart | typescript | rust | java | kotlin | Decides doors | Windows | Other required fields | Optional fields |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `limit` | Limit one measured value of each selected file. | decided | decided | decided | decided | decided | decided | yes | — | `metric`, `unit`, `max`, `source` | `applications`, `effect` |
| `forbidden_dependency` | Reject an import or an import chain across a selected boundary. | decided | without target symbol | without target symbol | decided | direct module imports only | refused | yes | `pair_dispatch`, `dynamic_import`, `edges`, `symbols`, `modules`, `every_module` | `source`, `target`, `include_type_checking` | `target_symbol`, `source_symbol_only`, `allowed_sources`, `source_match`, `target_match`, `target_kind`, `indirect`, `effect` |
| `forbidden_construct` | Reject selected source constructs. | decided | refused | refused | refused | refused | refused | yes | `pair_dispatch`, `edges`, `symbols`, `modules`, `every_module` | `source`, `constructs` | `allowed_sources`, `exact_sources`, `allowed_type_ignores`, `selector`, `effect` |
| `external_dependency_scope` | Restrict where an external dependency can be imported. | decided | decided | decided | decided | refused | refused | yes | `pair_dispatch`, `dynamic_import`, `edges`, `modules`, `every_module` | `dependency` | `allowed_sources`, `exact_sources`, `ecosystem`, `effect` |
| `complete_assignment` | Require one owner for each module. | decided | decided | decided | decided | refused | refused | yes | — | `source` | `effect` |
| `root_layout` | Restrict the immediate children of a root. | decided | decided | decided | decided | refused | refused | yes | — | `root`, `allowed_children` | `effect` |
| `complete_external_scope` | Reject undeclared external dependencies. | decided | decided | decided | decided | refused | refused | yes | `dynamic_import`, `edges`, `modules`, `every_module` | `source` | `effect` |
| `complete_requires` | Require a declared permission for each component dependency. | decided | decided | decided | compiler facts required | direct module imports only | refused | yes | `pair_dispatch`, `dynamic_import`, `edges`, `symbols`, `modules`, `every_module` | — | `include_type_checking`, `effect` |
| `layer_order` | Require declared dependencies to follow layer order. | decided | decided | decided | decided | refused | refused | yes | — | `layers` | `components`, `effect` |
| `no_component_cycles` | Reject component or module import cycles. | decided | decided | decided | compiler facts required | direct module imports only | refused | yes | `pair_dispatch`, `dynamic_import`, `edges`, `modules`, `every_module` | — | `level`, `components`, `effect` |
| `interface_boundary` | Require imports to use the declared public interface. | decided | decided | decided | compiler facts required | direct module imports only | refused | yes | `pair_dispatch`, `dynamic_import`, `edges`, `symbols`, `modules`, `every_module` | — | `include_type_checking`, `module_object_grants`, `effect` |
| `sibling_isolation` | Prevent peers from importing each other. | decided | decided | decided | compiler facts required | direct module imports only | refused | yes | `pair_dispatch`, `dynamic_import`, `edges`, `modules`, `every_module` | `members` | `include_type_checking`, `effect` |
| `unused_public` | Require each selected public name to have a user outside its component. | decided | refused | decided | compiler facts required | refused | refused | yes | `pair_dispatch`, `dynamic_import`, `edges`, `symbols`, `modules`, `every_module` | `source` | `item_kinds`, `external_users`, `effect` |
| `signature_conformity` | Require the declared signature of an operation to agree with the measured signature. | decided | decided | decided | compiler facts required | refused | refused | yes | — | — | `effect` |
| `FIXED-RUNTIME-LOAD` | Reject a runtime loader with a proved fixed target. | decided | decided | decided | decided | refused | refused | yes | `runtime_load` | — | — |
| `WINDOWS-ACCEPTED` | Require a complete inventory with no unapproved runtime window. | decided | decided | decided | decided | refused | refused | no | `all` | — | — |

### Class C forms in the catalog

| Form | Path | Need | Required fields | Optional fields |
| --- | --- | --- | --- | --- |
| `trojan_horse_reach` | `declarations.trojan_horse_reach[]` | State the possible loads and changes of a runtime site. | `id`, `provenance`, `module`, `rationale` | `covers`, `statement`, `user_code`, `trojan_horse`, `name`, `count`, `line`, `scope`, `changes`, `loads`, `loads_from` |
| `premises` | `declarations.premises[]` | Record a named premise and its provenance. | `id`, `provenance`, `name`, `rationale` | — |
| `public_api` | `declarations.public_api` | Declare names and types promised to external consumers. | — | `public_api_provenance` |
| `compat` | `declarations.compat[]` | Declare a permanent or migration compatibility shim. | `module`, `target`, `lifetime` | — |
| `covers` | `declarations.trojan_horse_reach[].covers` | State which module prefixes may use the bound name. | — | — |
| `user_code` | `declarations.trojan_horse_reach[].user_code` | Declare a Python evaluation site that runs code outside the product. | — | — |
| `uml` | `declarations.uml` | Declare a target model that generates comparison rules. | `schema_version` | `entities`, `relationships`, `scopes` |

<!-- END GENERATED RULE CATALOG -->

### Rule details

`WINDOWS-ACCEPTED` covers the runtime forms that a collector recognizes. In the catalog, "complete
inventory" means that no known gap hides a recognized form. It does not state that no other runtime
form exists.

`limit` checks a project ceiling for one measured value of each selected file. Set `metric` to
`physical_lines` and `unit` to `file`: the rule then counts the physical lines of UTF-8 files, a
project budget and not a language norm. Set `max` to a positive integer. It has no default.
`applications` lowers `max` for one component or module.
See [AD-4113](architecture/decisions/ad-4113-scoped-file-limits.md).

Use `source.include` for repository-relative Git globs and `source.exclude` to subtract paths.
For example, `"source": {"include": ["src/**/*.dart", "assets/**/*.css"]}` selects Dart and CSS files.
`*` matches within a path segment. Use `**` as a full segment to match across directories.
The selector applies to tracked files and unignored untracked files. Include or exclude test and
generated paths in the selector. The core has no built-in exemptions.

Any file over the budget fails the rule. A missing input or an empty selection gives UNKNOWN when
the scan finds no violation. See [AD-1870](architecture/decisions/ad-1870-file-size-is-a-contract-rule.md).

Set `unit` to `selection` to limit the sum across all selected files. The loader
refuses `applications` with `selection`. An unreadable file or an empty selection
gives UNKNOWN. A sum above `max` gives FAIL and names the largest files.

Git builds without the [negative pathspec fix](https://github.com/git/git/commit/16abad3360)
can misapply a broad exclusion to a narrower include. Both units can count too few or too many
files and give a wrong PASS or FAIL. Start the test exclusion at the same directory as the
include, as in the example. Upstream Git 2.56.0 includes the fix.

For example, limit the production code that agents write in `src/jobs`:

```json
{
  "id": "AGENT-JOB-SIZE",
  "kind": "limit",
  "metric": "physical_lines",
  "unit": "selection",
  "max": 2000,
  "source": {"include": ["src/jobs/**/*.py"], "exclude": ["src/jobs/**/tests/**"]},
  "rationale": "Limit the production code in jobs written by agents.",
  "provenance": ["AGENTS.md"],
  "decided_by": "architect",
  "effect": "enforce"
}
```

[AD-4](architecture/decisions/ad-04-module-length-alone-does-not-justify-a-split.md) governs the
fix. Split source only at a real responsibility seam. Never split by line number or publish an
internal helper to make a split work. Change the source or generator for emitted files. Never
split the output by hand.

TypeScript has partial evidence for `string_literal_compare`. It can show a violation,
but the partial inventory cannot prove absence. Dart can show an unused public item,
but cannot certify a complete public inventory. Dart and TypeScript can show a misplaced
class, but do not provide the Python class-absence receipt.

The five kinds marked **not ported** below describe their intended checks and the earlier
Python engine. The current core gives them no verdict other than UNKNOWN.

Import syntax with a literal target gives the same dependency edge whether the import is eager
or deferred. This includes TypeScript and JavaScript `import("./module")` and Dart `deferred as`
imports. TypeScript `import("module")` in a type position gives a type-only edge.
See [AD-1920](architecture/decisions/ad-1920-literal-targets-in-import-syntax-are-doors.md).

A runtime loader API with a proved fixed target, such as Python `importlib.import_module`
or `__import__`, or a CommonJS `require()` call, still fails `FIXED-RUNTIME-LOAD`.
The rule keeps the dependency evidence. An unknown loader binding or target withholds
only applicable dependency receipts; known violations remain FAIL. Nonempty or
unproved builtin `fromlist` retains the known base edge and adds uncertainty about
children. This proves dependency intent, not runtime loading or a public value API.
See [supported forms and limits](architecture/python-dynamic-dependencies.md).

The following rule descriptions apply to earlier releases. ArchKeel 5.0 refuses these
rule kinds when it loads a contract and gives a migration hint.

`call_owner` names `source`, a canonical `target`, and optional `allowed_sources`
(scope prefixes) or `exact_sources` (module or function). Native Python checks
direct calls to stable top-level functions and no-argument calls on freshly
constructed instances of plain classes. It reports a proved forbidden call
even when another call stays open. Incomplete call counts withhold PASS.
Computed targets, injected receivers, external providers and saved replies
remain outside this proof. See [AD-1002](architecture/decisions/ad-1002-call-ownership-checks-direct-function-witnesses.md)
and [AD-1027](architecture/decisions/ad-1027-call-ownership-uses-live-constructor-witnesses.md).
Earlier call binding forms are described in [AD-241](architecture/decisions/ad-241-call-ownership-policy.md)
and [AD-252](architecture/decisions/ad-252-bounded-call-identity.md).

`bounded_numeric_operand` selects an owned `source`, `form` (`binary`,
`augmented` or `both`), case-sensitive `terminal_suffix`, and nonnegative
`minimum_value`. It observes `%` and `%=` operations whose written left operand
is a Name or Attribute; the terminal identifier must end with the suffix. Exact
integer/Boolean literals, unary signs, bounded powers and unique preceding local
or module aliases can prove the RHS value. A known value below the threshold is
FAIL; unsupported or unstable RHS values remain UNKNOWN. An empty, missing or
incomplete selected source cannot certify PASS. See
[AD-246](architecture/decisions/ad-246-bounded-numeric-operand.md) for proof
limits and receipt behavior.

`forbidden_call_argument` names a source scope, canonical target and formal
parameter. Python collector facts preserve positional, keyword and spread
actuals with evidence; Core binds explicit actuals to the observed signature
without applying defaults. Only written string constants at the selected
formal violate the rule. An invalid bind, spread, missing signature or
unproven target/receiver leaves the scope UNKNOWN. Calls without canonical
binding carry null argument facts; a proven call with no actuals carries an
empty list. See
[AD-247](architecture/decisions/ad-247-written-call-arguments-bind-to-observed-formals.md).
`forbidden_effect_under_condition` selects a Boolean parameter or declared Boolean member,
canonical effect target, and source scope. It proves truth/negation, `if`/`else`, ternary,
and early `return`/`raise` paths; it may follow one unique private helper with bound actuals.
Unconditional effects are reachable while the condition is true. Stale or unsupported flow,
missing declarations, helper chains and recursion remain UNKNOWN. See
[AD-250](architecture/decisions/ad-250-bounded-guarded-effect-ownership.md).

`catalog_argument` selects a source scope, canonical operation, formal parameter and enum owner. It accepts exact string values declared by that enum and canonical enum member expressions; overlays name separate enum owners. Wrong string literals FAIL. A PASS needs each read of the enum that the collector resolves, in the whole snapshot, to be a member passed to the selected operation. So the rule passes only when the enum is used for nothing but arguments to that one operation. That operation may only compare or index its parameters, so `return key` keeps it UNKNOWN ([AD-279](architecture/decisions/ad-279-a-catalog-target-only-compares-or-indexes-its-arguments.md)). `OptionKey('page_size')`, `OptionKey.PAGE_SIZE.value` or a star re-export elsewhere keeps it UNKNOWN. An annotation read does not count. A runtime consumer of annotations (Pydantic models, `validate_call`, FastAPI signatures) can build an enum member from a string, and the code can then change it. The rule does not see this and can still PASS. This is a documented limit ([AD-251](architecture/decisions/ad-251-catalog-arguments-and-source-usage.md), #753). A read in a call inside an annotation, such as `Annotated[str, keep(OptionKey.PAGE_SIZE)]`, and an annotation on a wrapped line, such as a long signature split over lines, keep it UNKNOWN. [AD-277](architecture/decisions/ad-277-references-record-write-targets-chain-prefixes-and-enum-reexports.md) lists the reads the collector does not resolve. Dynamic arguments, unresolved calls, or ambiguous catalog owners remain UNKNOWN. `catalog_use` requires each enum entry (or a named member) to have a real value/attribute read in its selected scope. Optional paired `target` and `parameter` fields also count a matching string actual only when it is bound to the selected, proven read operation. A same-text argument to another call does not count; dynamic selected actuals keep absence UNKNOWN. Comments, docstrings, definitions and annotation-only references do not count. `TYPE_CHECKING` reads count syntactically. Prefix scope matching remains the default; `source_match: "exact"` selects one module or scope. Catalog rules are Python-only and require observation 2.9 and contract 3.14. See [AD-251](architecture/decisions/ad-251-catalog-arguments-and-source-usage.md).
`source_ownership` in the earlier Python engine uses `retired` to select `symbols` with the `definition`,
`read`, `write` and/or `delete` roles. `confined` selects `symbols` with an `owner`, or
formal `parameters` with a `value_owner`; choose the corresponding role subset, including
`value_transfer`, `parameter_default` and `fallback` only where evidence supports it.
Resolved references must match a unique admitted reference at the same source location.
Literal defaults/fallbacks carry no reference target; unsupported expressions remain
UNKNOWN. Dictionary callable transfers are bounded to direct names and zero-argument
lambda calls. Missing, ambiguous, mutated or unlinked source evidence cannot certify a
rule. See [AD-249](architecture/decisions/ad-249-source-ownership-defaults.md).

### Ownership and dependency decisions

`packages` owns descendants; `exact_modules` owns only named modules. Competing
owners have no precedence. `namespace` adds physical placement policy without
changing semantic ownership. Choose a type's owner before applying placement rules.

With `complete_requires`, each source component's `requires` lists its permitted
outbound pairs; missing or empty lists forbid them. Optional `through` restricts
the required component's module prefixes. It also accepts exact `module:Symbol`
ports: a named import must prove both that module and that symbol. Unexpanded
wildcards remain UNKNOWN when the decision needs a specific name; an unrelated
module remains forbidden. Module-prefix and empty permissions are unchanged.
Targets must exist in the same contract.
Without this rule, pairs remain explicitly allowed/forbidden decisions; missing
pairs are open. Narrow symbol/submodule rules do not decide a whole pair.
Earlier releases used `allowed_dependency` to record permission without an observed import.
ArchKeel 5.0 uses `requires` and `public` for written dependencies.

Contract **3.4.0** adds optional `source_match` and `target_match` on
`forbidden_dependency`, each `"prefix"` (the unchanged default) or `"exact"`.
An exact selector names only that module, excluding descendants and sibling names.
For example, source `sample.caller` and target `sample.errors`, both exact, reject
only the aggregate import; `sample.errors.base` and callers below
`sample.caller` are outside this rule. Ownership does not change.

Only prefix/prefix rules without `target_symbol` can decide a whole component
pair when both selectors name its declared packages. Any exact endpoint keeps
module selection, including in nested contracts, receipts and saved reports.
Missing exact source or target subjects remain UNKNOWN. Switching prefix to exact
removes restrictions and requires a widening amendment; the reverse narrows policy.
Earlier contract versions reject the new fields; omitted defaults retain canonical
bytes and digests. `target_symbol`, type-checking filters and allowances keep their
existing meanings.

For a Python module dependency, a written call without a written import of its target
can hold the rule at UNKNOWN. This occurs if Pyrefly finds the target in the forbidden module,
or if Pyrefly finds no target and the forbidden module declares that name. The finding names
the file, the line, the name and the module. A proven forbidden import still gives FAIL.
See [AD-4522](architecture/decisions/ad-4522-hold-python-module-dependencies-for-open-call-names.md).

For a Rust module dependency, a written method call or a call of a workspace macro holds the rule in the same
way, if the forbidden module declares that name. A direct rule between modules needs no compiler facts
([AD-4107](architecture/decisions/ad-4107-govern-structural-boundaries.md#amendment-what-a-pass-states)).
A rule with `indirect` or `target_symbol` needs them for a PASS.

A `forbidden_dependency` with `target_symbol` forbids the use of one item, for
example the vocabulary of the languages in a crate that must name no language
(AD-668). An import uses the item when it names it, by its own name or through a
re-export under another name (`pub use vocab::Profile as Lang`). A glob is UNKNOWN.
A route that the collector does not prove is UNKNOWN when some import of the run
binds the item under another name. A type alias is an item of its own, in the
same way as a function that returns the type: the alias itself names the item.

Contract **3.19.0** adds `source_symbol_only: true` to `forbidden_dependency` with
`target_symbol` (AD-924). It checks names in source and through name routes, not
the inferred type of a dot-call receiver. A gap about execution alone does not
hold this rule when the live collector proves that distinction. An open name
route still holds the rule. Omitting `source_symbol_only` keeps the prior
behavior.

By default, `forbidden_dependency` checks direct dependencies. In every language, an import
through a re-export depends on the module it names. For example, `user` imports `thing` from
`compat`, which re-exports `thing` from `shared`. The edges are `user -> compat -> shared`.
A rule from `user` to `shared` gives PASS by default when the scan proves there is no direct use.
With `indirect: true` (contract **3.21.0**, AD-1085), that rule gives FAIL because the chain
reaches `shared`.
- A chain gives one violation for each source module that has no direct violation. It is the
  chain with the fewest imports. On a tie, the smaller module name wins, so one run always gives
  one chain. The report shows each hop with its file and line.
- `include_type_checking` applies to each hop. A declared trojan horse reach is a possible
  import, so a chain can use it and the hop reads `possible`.
- `allowed_sources` exempts the first module of a chain only. An allowed module can still be a
  middle hop of the chain of another source.
- No chain is PASS only when the scan is complete. The rule reads the imports of every module:
  an import by a computed name or an unresolved import in any module is UNKNOWN, never PASS.
- `indirect` needs a module target. It refuses `target_symbol` and
  `target_kind: "import_namespace"`. `call_owner` and `layer_order` have no `indirect`.

Contract **3.16.0** adds `unused_public` (AD-670). Each module-level item below
`source` that the code declares public must have a user in another component: an
import of that component names the item, by its own name or by a re-export route.
Another target of the same package, such as its binary, counts too (AD-622).
`item_kinds` limits the rule to some kinds (`function`, `class`, `constant`,
`static_constant`, `type_alias`, `binding`, `alias`, `dynamic_binding`, `macro`).
A user outside the scan is stated by name in `external_users` (`module:Name`), with
its consumer and a reason. No other exemption exists. An item with no proven user
is FAIL. It is UNKNOWN instead when a use may exist that the facts do not show:
- another component takes its module by a glob, by a whole-module import or
  through a macro body;
- another component names the item through a route that is not proven;
- the item is a type, the language needs public types in a public signature (Rust,
  TypeScript), and a signature of a used item may need it.

In Python and Dart, the rule judges a type by its name like any other item.
Before changing it, check external consumers and types used only in public signatures.
A Dart caller can use an inferred type without naming it. Record an external promise
in `declarations.public_api`. For an external user of `unused_public`, also use
`external_users`; the declaration alone is not an exemption.

A PASS needs a collector that states every public symbol. If the rule needs an
`external_users` entry, an independent review of the exact entry and commit can give
CONDITIONAL PASS. Without that review, the rule stays UNKNOWN unless a violation proves FAIL.
See [AD-3635](architecture/decisions/ad-3635-review-external-users-at-the-scanned-commit.md).

Contract **3.17.0** adds `declarations.premises` (AD-764): the premises that the
contract states by name, each with an `id`, a `name`, a `rationale` and a
`provenance`. A premise is a claim about what the scan cannot see, never a proof.
A rule that rests on a premise reads "PASS under <premise>" in the text, the
frame (`premises`, `assuming`) and the report. The names that the core knows:
`standard_library_unchanged` ("the premise that outside code leaves the standard library unchanged"). A
`boundary_types` rule rests on it: a type of the standard library that the collector names, and a
definition with a standard decorator that it models, count only under it (AD-782). An unknown name refuses
the contract. A declared trojan horse reach (AD-664) and a stated external user are premises of the same
kind, with their own keys.

Core and reports share immutable typed selections, including all packages and exact
modules of a uniquely selected legacy component pair. Component display labels do
not affect matching. See [dependency selection](architecture/dependency-selection.md)
for the type and responsibility boundary.

Contract **3.5.0** adds `target_kind: "import_namespace"` on
`forbidden_dependency`. This explicitly prohibits an import name even when no
target module exists, for example source `sample.caller` and target
`sample.retired`. Complete scanned source can prove PASS when no matching import
exists; observed absolute and resolved relative imports prove FAIL. Missing or
incomplete source evidence stays UNKNOWN. This declaration does not create a
module, infer ownership or certify runtime loading.

The default `target_kind: "module"` retains target-subject and namespace checks,
including diagnostics for misspelled or unscanned targets. Import-name intent
uses the same exact/prefix matching, symbol filters, type-checking scope and
exact allowed-source exceptions, without expanding either endpoint to other
packages owned by a component. The intent is recorded in declarations and
canonical contracts. Switching module intent to import-name intent is widening;
earlier contract versions reject the field. Omitted defaults keep legacy bytes.

`forbidden_dependency.allowed_sources` is exact. Other scoped allowances use
prefix `allowed_sources` and exact `exact_sources`. Type-checking filters affect
rule evaluation, not cycle graph collection. Component and module cycles differ;
choose both rules if both matter. Known SCC contractions can shrink baselines.

`external_dependency_scope.ecosystem` names the ecosystem of the dependency: `cargo`, `pypi`,
`npm`, `pub`, `maven` or `{"standard": "<language>"}`. Then only a library of exactly that
ecosystem matches. Without the field, the rule reads the ecosystem of its sources. If the project
uses the name in two ecosystems, the rule reads it in each ecosystem: never PASS; FAIL when one reading has a violation; UNKNOWN when none has.
The reason names each use (#3055). The text of such a FAIL, for `external_dependency_scope` and
`complete_external_scope`, says that the rule does not name its library, names the uses in the
values of the field (for example `"cargo", "pypi"`), and names the field `ecosystem` as the way to
make the rule exact. A rule whose sources have two languages names one library when only one
ecosystem uses the name and the sources include that ecosystem. Then it governs that library.

A rule on a name outside the project is UNKNOWN when an observed import can reach that name without
naming it (#3088).
This applies to `external_dependency_scope`, to `forbidden_dependency` with
`target_kind: "import_namespace"`, and to a `module` target that no scanned module matches.

| The import names | Example: import / rule target | Result |
|---|---|---|
| The target or a part of it | `from os import path` / `os.path` | FAIL outside the allowed sources |
| A module or package above the target | `import os` / `os.path`; crate `std` / `std.process`; `lib` / `lib/deep` | UNKNOWN |
| Another part, and it binds a module above the target | `import os.path` / `os.system` | UNKNOWN |
| A built-in name that resolves to a package or a project file | npm `events` / `node:events` | UNKNOWN |
| Something else | `serde` / `tokio` | no effect on PASS |

A Node built-in is one module in each written form. `events` and `node:events` are the same target,
and `fs/promises` is a part of `fs` (#3085). A module that exists only with the prefix, for example
`node:test`, keeps the prefix. An `external_dependency_scope` rule without `ecosystem` reads these
relations in each ecosystem.

An exception entry that no subject of its rule uses is a named defect
([AD-1070](architecture/decisions/ad-1070-an-exception-entry-that-no-subject-uses-is-a-named-gap.md)).
It protects nothing and can hide a new violation later. The core reports it as the gap
`unused_allowance` with the rule id, the field and the entry. Its count is UNKNOWN, not FAIL:
the contract is stale, and the code is not wrong. The rule keeps its own verdict. The row holds
back a PASS: a run without a FAIL reads UNKNOWN with exit 3. A subject is an import, class, call, construct or public facade that the
rule judges before its exceptions apply. The check covers these fields:

- `forbidden_dependency.allowed_sources`
- `allowed_sources` and `exact_sources` of `external_dependency_scope`, `symbol_placement`,
  `call_owner`, `forbidden_construct` and `boundary_types`
- `forbidden_construct.allowed_type_ignores`

`boundary_types.allowed_positions` keeps its own gap `boundary_type_allowance_stale`.
`allowed_dependency` records permission without an observed import, so it has no check. A rule
of a kind that the collector proves only in part reports nothing while it judges no subject.

### Interfaces and types

See the [language recipes](recipes.md) for ports, launch wiring and dispatch limits.

`signature_conformity` compares the declared signature of an operation with the written annotation
text. It compares builtin types, `optional`, `list`, `map` and `tuple`. It does not compare a
declared named type (`opaque`, `record`, `alias`) with the annotation. A named type in a
signature is `UNKNOWN` for Python and Rust, and the `binding` of that type is not read. A wrong `binding`
therefore gives the same verdict as a right one. Without the rule, the gap
`hygiene:S8 signature conformity` holds the run. See
[a type binding is not checked against signatures](known-limits.md#a-type-binding-is-not-checked-against-signatures).

Contract **3.6.0** adds exact caller-scoped `interface_boundary.module_object_grants`.
A grant permits only a proven module-object import; named symbols still use the
component's existing `public` list. See [module-object grants](architecture/module-object-grants.md)
for syntax, evidence limits, versioning and widening behavior.

`public` governs component crossings; `module:Name` publishes one name, while a
module entry uses its export surface. A cross-component import or proven facade
signature can establish use. Unbuilt interfaces belong in `planned`; built but
unreached entries remain target work. Reached entries need promotion to public.
Publication does not establish cohesion or runtime access control.

The following type rule descriptions apply to earlier releases. ArchKeel 5.0 refuses
`boundary_types` and `protocol_declarations` when it loads a contract.

In earlier releases an allowance selects one broad leaf by `container_depth` (absent: 0), also
inside a statically proven type alias; see [AD-1670](architecture/decisions/ad-1670-an-exact-boundary-allowance-reads-a-container-depth-and-a-proven-alias.md).
`boundary_types` inspects declared facade signatures and supported model fields,
not every helper. Types published by their actual owner, builtins, enums and
Pydantic models qualify. Broad maps and native `object` need reviewed exact
allowances. `allowed_positions` removes only its matching finding; other member
findings and UNKNOWNs remain. Accepted opacity never proves type closure.
Contract **3.9.0** adds `protocol_declarations` for API roles that must name a
canonical scanned `Protocol`. Its `source` scopes all current and future declarations;
each closed selector names a `parameter` or annotated class `member`, exact name,
and `public` or `all` visibility. The `protocol` is a canonical dotted source symbol.
Selectors require that exact Protocol; set `optional: true` only when exactly
`Protocol | None` or `Optional[Protocol]` is allowed. Other union arms fail.
Statically proven single-name `TypeAlias` chains resolve to their target; unsupported
alias shapes, including union-valued aliases, are UNKNOWN. Missing annotations,
`object` and `Any` fail when their bindings are proven. Ambiguous or unresolved
aliases give UNKNOWN. A live initializer that can change a required binding also
gives UNKNOWN. An unread position does not erase a proven violation at another
position. This checks
declaration identity only; MyPy checks assignability and #356 owns structural
conformance. See [AD-254](architecture/decisions/ad-254-canonical-protocol-declarations.md).
Static re-exports of a proven stdlib overload group expose every declared signature,
excluding the implementation signature. Incomplete groups, unproven decorators and
uncertain routes remain UNKNOWN.
For a DTO's native map value, combine `field_path` with `container_depth` and
the complete field `annotation`. Only one alias-free map and literal `object`
or `list[object]` value can match. Depth counts containers from the signature,
including containers before the DTO; fields and unions do not add depth.
The outer map needs a separate allowance. An inline union can also select alternative
maps with proven string keys: string-valued arms plus exactly one `object` or
`list[object]` arm. The complete root or field annotation permits those outer
maps; a separate depth selector permits only the native value. Nested simultaneous
maps, aliases, unknown arms and repeated native values grant nothing through this
union rule. See [AD-216](architecture/decisions/ad-216-native-mapping-alternatives.md)
and its tests. Ambiguous paths or occurrences grant nothing.
For one direct `Mapping[str, list[dict[str, object]]]` signature, use the complete
annotation with three separate allowances: no depth for the outer map,
`mapping_depth: 2` for the inner map, and both `mapping_depth: 2` and
`container_depth: 3` for its `object` value. This requires a proven, alias-free
map → list → map → object chain; tuple wrappers, DTO fields and union arms do
not qualify. See [AD-217](architecture/decisions/ad-217-nested-map-allowances.md).
For a direct `Iterable[object]` or `Iterable[object] | None` signature, an exact
callable, position, complete annotation, empty `field_path` and
`container_depth: 1` permit one native element. Standard `typing` or
`collections.abc` origin and builtin `object` must be proven. Aliases, DTO fields,
wrappers, other collections and additional union arms do not qualify. The fact
retains accepted opacity; iteration structure does not establish type closure.
See [AD-218](architecture/decisions/ad-218-native-iterable-elements-use-proven-signatures.md).
Contract 3.0 adds an optional `alias_body` pair: nonempty `origin` and `shape`.
It binds one direct, uniquely resolved nongeneric alias of the exact family
`tuple[tuple[str, list[object]] | tuple[str, list[object], module.Metadata], list[dict[str, object]]]`.
Keep the literal alias annotation, empty `field_path` and no `mapping_depth`.
No `container_depth` permits its unique map at depth 2; a separate depth-3
selector accepts its THREE syntactic native leaves, before deduplication.
Metadata fields remain independently checked. Changed origin/body, chains,
wrappers, ambiguous bindings or extra occurrences grant nothing.
A proven standard `TypedDict` metadata header with literal `total=True` or
`total=False` also qualifies; dynamic or ambiguous headers fail closed.
Header proof never establishes field closure.
Direct stdlib `typing.TypedDict` supports default `total` too. With proven
factory creation and member binding, `boundary_types` checks declared value
fields without treating inherited dict operations as declared methods. Mutation,
namespace escape and incomplete source proof retain UNKNOWN.
`origin` follows proven module renames for comparison; the byte-exact opaque
`shape` never does. Changing an embedded metadata name needs an explicit
binding amendment. Old contract versions reject this opt-in field; absent
bindings preserve their existing behavior. See
[AD-220](architecture/decisions/ad-220-exact-alias-body-permissions.md).
Contract **3.1.0** also permits an outer union of at least two distinct proven
maps at depth 0 and empty `field_path`: keys are builtin `str`, exact
`tuple[int, int]`, or ordered `str | None`; values are builtin `str`, `int`,
or `float`. One direct nullable-string key alias may use an exact
`key_alias_body: {origin, shape}`. A named root with an aliased key needs both
pairs; partial inline needs only the key pair; fully expanded inline needs
neither (fully expanded named needs only the root pair). Bindings preserve
complete ordered shapes and actual providers. Chains, wrappers, repeated maps,
native/unknown arms, unsupported keys/values and stale or malformed bindings
fail closed. Target shows declarations; Actual/Diff retain applied source
proof. A grant certifies no runtime homogeneity, copy behavior or type closure.
See [AD-221](architecture/decisions/ad-221-exact-key-alias-unions.md).
Contract **3.2.0** adds `literal_mapping_arm` for one exact directly written
outer arm, with the full annotation and empty `field_path`. It selects a proven
builtin `dict[str, V]` root header, or immediate `list[dict[str, str]]` /
`list[dict[str, object]]` map. Root requires exactly one root map; all value
findings and UNKNOWNs remain. Duplicate or aliased contributors, wrappers,
fields and missing proof grant nothing. Do not combine it with depth or alias
selectors. Absent fields preserve 3.1 behavior. See
[AD-222](architecture/decisions/ad-222-literal-mapping-arms.md).
Contract **3.3.0** permits a separate `container_depth` on a literal arm to
accept only its uniquely proven builtin `object` value. Other equal object
occurrences, unresolved arms and wrong depths grant nothing.
`native_mapping: true` explicitly accepts unknown key/value schemas at an exact
`dict`, `dict | None`, or `list[dict]` declaration. A DTO field requires its exact
path and unique alias-free declaration; a root accepts only `dict` or `dict | None`.
Other selectors cannot be combined with this flag. Facts retain accepted opacity,
provenance and UNKNOWNs. These permissions require 3.3; absent grants preserve
older behavior.
See [boundary examples](https://github.com/rapiddweller/archkeel/blob/4.0.1/tests/test_boundary_types_facades.py) before choosing
selectors. Aliases, inheritance, re-exports and unsupported forms require proof.

`forbidden_construct` is syntactic, not a type checker. Its `source` may select a
module/package or an observed class, function or method by qualified name. Named
owners require actual symbol evidence from the rule's scanned module scope; a
missing owner or an owner outside an `inside` mount remains UNKNOWN. Owner receipts
cite those symbols and do not extend the rule to the containing module. Incomplete
source coverage still prevents PASS. On Python, each module is decided on its own: a form that can hide a site
(`f = hasattr`, `import builtins`) holds only the rules that judge that module (AD-1496). Aliases/shadowing are limits. Exact type-ignore
allowances bind scope, line, AST statement and tag; moving or changing them needs
review.

Contract 3.11 adds an optional closed `selector` record with `receiver`, `role`,
`member` and, for value comparisons, `literal`. Supported roles are `read`,
`write`, `call`, `reflect`, `constructor`, `type_probe`, `equality`,
`membership`, `match`, `startswith` and `endswith`. It selects one nominal
receiver/member role; it does not turn arbitrary predicates into policy. The
Python observer's selector facts require observation 2.6. Dynamic names and
unproven receiver/member identity yield UNKNOWN, and older readers reject facts
relabelled to an earlier version. See [AD-248](architecture/decisions/ad-248-construct-selectors.md).

The native TypeScript/JavaScript collector provides PARTIAL evidence for written
string equality/inequality and `switch` case literals, including plain templates
and simple parentheses. A witnessed occurrence can FAIL; an empty inventory
remains UNKNOWN. Method forms and propagated constants remain outside this
increment. See [supported forms and receipt compatibility](architecture/typescript-written-string-controls.md).

ArchKeel's own dependency-policy component uses the existing
`string_literal_compare` construct rule to protect closed selector modes. Native
source mutations check literal equality, membership, `match` and `Final[str]`
disguises. See the [migration scope](architecture/typed-control-migration.md) for
the protected API, legitimate wire/name data and remaining vocabularies.

### Nested and independent intent

Explicit `inside` mounts evaluate child contracts over the same scan. Paths are
relative to `--root`; labels and rules are local and mount-qualified. No directory
implicitly creates a boundary. Child public interfaces govern siblings; the
parent's outward API is independent and ancestor restrictions still apply.
Unsupported declarations or invalid mounts fail closed.

On `main`, `validate` and `report` read these trees in the core. The frame names each
contract file and its SHA-256. The shell checks those bytes before it prints a verdict.
A changed nested contract cannot reuse an old PASS frame, even when the root contract,
Git head and dirty state stay unchanged ([AD-438](architecture/decisions/ad-438-the-default-scan-reads-and-binds-every-inside-contract.md)).

Contract 2.2 adds independent `declarations.uml`; see [UML conformance](architecture/uml-model-target.md).
Contract 2.3 adds component `layer` and `layer_order`: ordered inner-to-outer layers
forbid earlier-to-later declared requirements. Missing affected layers remain
UNKNOWN. Older contracts retain their bytes and reject unsupported new fields.

## Class B: regression checks

Revision checks compare counts, exact ratios and semantic fingerprints under
comparable inputs. Stable counts can hide replacements; fingerprints cover
supported changes, not design quality. Existing UNKNOWN remains UNKNOWN even if
nothing regresses. `check` runs them; it is not on `main` ([state of `main`](reference.md#state-of-main)).

The facade, coupling and measurement budgets are not carried into 5.0 ([AD-3431](architecture/decisions/ad-3431-name-budgets-are-not-carried-into-5-0.md)):
an `interface_boundary` rule and the `through` list of a `requires` entry name what may cross.

Use the [target-first loop of release 4.0.1](https://github.com/rapiddweller/archkeel/blob/4.0.1/docs/target-first.md) to preserve intent and
gate widening. New permissions, removed restrictions and unclassified changes
need an amendment bound to the exact contract.

## Class C: declarations

Declarations record context and independently authored intent. Their presence,
references and provenance can be checked; truth and responsibility fulfillment
cannot. `public_api` promises external consumers names and exposed types, without
an unused-consumer check.

`declarations.compat` records permanent or migration shims. A shim has only imports
and literal exports resolving to its target; product imports must avoid it.
Migration shims remain visible work.

Contract **3.15.0** adds `declarations.trojan_horse_reach` (AD-664). One record names one trojan horse site
(`module`, `trojan_horse`, and `line` or `scope`) and the module prefixes that the trojan horse may import
(`loads`) or change (`changes`). The forms are `eval`, `exec`, `compile`, `unpickle`, `loader`,
`dunder_import` and `computed_key`. The reach is a premise, not a proof: a PASS that rests on it
is "PASS under N declared reaches", and a declared load is a possible edge that a rule
can forbid. A declaration that matches no trojan horse, more than one trojan horse or an invalid reach is a
named defect and is never applied; without a declaration a trojan horse stays UNKNOWN. The frame row
`trojan_horse_reach[]` and the text list name the `rationale` of each applied declaration, so a reader sees
the id, the site and the reason next to the verdict.
Legacy reach declarations do not close a window in `WINDOWS-ACCEPTED`. An eligible site needs
the approval fields in [AD-1810](architecture/decisions/ad-1810-independent-approval-closes-one-runtime-window.md).

A record that names a `scope` must also state `statement`, the hash that the collector prints for the code of the
site (AD-1480). Without it the record is `trojan_horse_reach.invalid` and never applies: add the hash or drop the
scope. The record is anchored by the module, the form or `name`, the scope and the hash. If the
anchor matches more than one site, the `line` must select exactly one. Otherwise, the record
is `trojan_horse_reach.ambiguous`. A site that changes, moves to a different scope, or no longer
exists gives `trojan_horse_reach.unmatched`. Its row lists nearby sites and their hashes. A record
with a `line` and no `scope` needs the exact `line`. The scope of a module-level site is the empty text.

The contract reader preserves the historical `count` field from schema 3.20.0. Verification reports
`trojan_horse_reach.invalid` for any record with this field. Remove that record. Use a written
dependency or leave the window open. For a uniquely witnessed operation, use one entry in
`declarations.window_patterns` (schema 3.25.0 or later) when the run can verify an independent human
approval.

For a computed TypeScript `import()`, use `loader` and name its module and line. The collector
does not state the enclosing scope, so a scope selector does not match.
Use qualified module names or prefixes, not the import specifier text. The frame lists scanned
targets under `trojan_horse_reach[].possible_loads`. These are possible dependencies, not observed
imports. Boundary and cycle rules use them, but the observed topology does not count them.
The cycle rule checks the contract graph. A graph cycle does not show that its imports run together.
If two sites match the same line, the declaration applies to neither and the gap stays open.

Contract 3.20.0 adds `covers` (AD-1056): module prefixes whose use of the bound name the contract accepts. A module that can reach the name and lies below no prefix refuses the declaration. The row lists the covered modules in `covered`.

Contract **3.23.0** adds `user_code: true` on a `trojan_horse_reach` record (#2239, AD-1620): the site runs
user input, such as the text of an expression or a plugin, not a module of the product. Rules for the record:
the form is `eval`, `exec` or `compile` (named by form, not by `name`); `loads` and `loads_from` are absent; `changes`
is `[]`; and the contract declares the premise `user_code_outside_product` in `declarations.premises`, with
provenance. The premise says: the code that the site runs is user input, adds no product edge and changes no
product module, no `sys.modules` entry, no import hook and no builtin. A record that breaks the shape is a
contract problem and is never applied. Without a record the site stays `every_module`. The model reads the record (AD-1680): the site's rules are decided, and a PASS that rests on it reads
"PASS under premise user_code_outside_product (user-code site <id>)", not "declared reach". The record is refused (not applied, gap
`trojan_horse_reach.invalid`) when the call hands the names of the product to the code (`eval(text)`,
`globals()`, `vars()`, `locals()`, `__dict__`, `sys.modules[...]`) or when the module of the site changes the
import system. A fresh dict stands, and so does a namespace that the scan cannot classify: the premise is a
claim, not a proof.

`loads` is the existing AD-664 prefix premise. It does not read a target list from source code.
Contract **3.18.0** adds `loads_from` for a direct Python `importlib.import_module` call
(AD-906). Use it instead of `loads`. Give the module and line of the call as usual.
Use the exact call text and one `{}` segment in the template:

```json
{"constant": "app.registry:STAGE_NAMES", "template": "app.{}.interface",
 "call": "importlib.import_module(f'app.{name}.interface')"}
```

The scan reads the stable module-level tuple `STAGE_NAMES` on every run.
It expands each literal member to one exact module name. It does not execute source code.
A missing tuple, a changed call, or a missing target leaves the rule `UNKNOWN`.
The contract still claims that all calls use only those targets and that the declared
`changes` are complete. The rule's qualified PASS names the binding and source line.

```json
{"id": "TROJAN-HORSE-FORMULA", "module": "app.calc", "trojan_horse": "eval", "scope": "Formula.value",
 "loads": [], "changes": [], "rationale": "The text is a formula of numbers.",
 "provenance": ["docs/calc.md"]}
```

### Window patterns

Each `declarations.window_patterns` entry states one premise. It binds an exact operation or a
complete class of operations. The first class covers only Python receiver writes where the scan
cannot prove own state. The component, cause and all operation witnesses must match.

Use `windows(component="io", draft_own_state=true)` in MCP. Join `site.sites` and `site.excluded`
separately across pages. Ambiguous writes stay open. Both lists bind the review. Call
`contract_edit` with `op: add_window_class`. The agent writes a proposal. A human must review the
final `entry_digest` in GitHub. See [AD-2695](architecture/decisions/ad-2695-review-one-complete-class-of-receiver-writes.md).
The frame keeps each approved site under `approval.pattern_id`. A changed set reopens the class.
Read `window_patterns[rule][id].delta` for the added and removed witnesses.

## Class D: review claims

Unreferenced symbols, unread bindings, repeated logic and type fan-in are review
candidates, never verdicts or scores. Missing signals mean UNKNOWN, not zero.
Outside consumers and runtime dispatch can invalidate a
candidate. Inspect evidence before deleting code or adding boundaries.

The report shows component sizes separately as a neutral Structure overview,
including every measured component and explicit unavailable values. Module and
edge counts alone establish no boundary defect or split recommendation. Existing
canonical size claims remain available for compatibility.

<a id="migrating-from-1-1-0"></a>

## Migrating from 1.1.0

Keep top-level components/rules. Move class-C fields under `declarations`, retaining
names and provenance. Set `schema_version` to `2.1.0`; omit unused arrays. Add
requirements and `complete_requires` only after deciding dependency intent.
Run `archkeel validate --root . --json` and review the diff.

Old root-only amendments for mounted contract trees need regeneration and review.
V2 amendments bind canonical before/after baseline policy; legacy v1 supports
contract-only comparisons. Missing baseline and empty baseline differ. Explicit
stale records fail even without widening. Attribution text does not authenticate
approval.
