# AD-4461 Match rule scope to live evidence

**Status.** Proposal for owner review. Amends [AD-4453](ad-4453-return-typed-syntax-replies.md).
The evidence budget in [AD-4454](ad-4454-budget-evidence-collection-by-consumer-and-cost.md) applies.

## Reason

The language tables mixed three questions. Can a producer supply a fact?
Did this scan collect it? Does the rule need it? Java already read import
directives. A dependency rule could use some of them without a compiler.
The same separation matters for cost. A second query on one snapshot
needs its coverage, but a new scan must establish its own coverage.

## Decision

- Runner keeps build features, discovery settings and accepted claims with
  each producer. Keep the exhaustive Rust dispatch for different behavior.
  Register a test source selector instead of a flag and a separate check.
  A process launch and an HTTP route need separate permissions.
  Apply Code settings to the typed resolver. Only the Rust producer reads
  extra tool inputs. Read them once when the scope includes Rust.
  Keep Rust lock path selection in an independent module. Source inventory
  calls it before toolchain identity can read that inventory. A re-export
  through the producer introduces a module cycle.
  The typed syntax request supplies the extension to both Git selection and
  the shared inventory. The selected collector supplies its parser.
- Discovery and the catalog read the same list of linked profiles.
  Each profile maps to a language. Keep the enum and its methods explicit.
  The Rust syntax inventory cannot see methods that a macro generates.
  The FACTS tests compare the output schema of the enum with the list.
  This detects an omitted profile even if all matches compile.
  Protocol 15 still refuses saved Java and Kotlin replies.
- FACTS describes possible evidence in `Language`. Core uses it for the rule
  catalog and admission. A linked scan must supply both import and gap
  sections to establish a direct inventory. An empty section and a missing
  section have different meanings. Model derives relations. A joined profile
  needs coverage from every part. Eval owns the rule scope and the verdict.
  Core uses the same scope test at admission.
- A Rust source import can name a symbol even when the compiler did not
  run. Keep that observation. Boundary checks still require the compiler
  bindings in [AD-3426](ad-3426-one-path-for-the-compiler-evidence-of-a-rust-scan.md).
  Missing bindings leave these checks open. Layout checks can still decide.
- Core selects file size limits in one place. The collection key must
  cover the same inputs that the scan measures.
- Report indexes relation evidence by file, line, end line and column.
  The first call on a line could change a second call's location.
  Each store keeps its own local numbers. Symbols and review links
  retain their line keys, even when a function body changes length.
  Each source candidate keeps the producer's evidence IDs for the call
  and declaration. Window evidence retains its own IDs.
  Report joins a line preview to its original by evidence ID, file and line
  before it assigns a store number. A preview must not add a second site.
  Explorer reads the first site of each call in its own store before it
  combines the results. A missing site leaves the call without a location.
- Base and Code use the same Python test selection for plain definitions.
  Code reuses these rows and adds marker evidence. Independent selection
  made the reported count disagree with the searchable tests in HTTPX.
- Code search also needs non-local Python calls in function bodies.
  Keep their exact sites with the navigation-only bodies. A source
  candidate can name a declaration. Keep these sites out of the verified
  call index and direct call proof. Base retains its existing counts.
- For explicit Java roots, collect direct imports during the syntax pass.
  Keep each intact site, including sites in a file with other syntax errors.
  A link requires a unique top-level declaration. Its qualified name, the
  import and the file module must match exactly. Keep other names unresolved.
  Use the grammar identifiers for package names. Spaces and comments inside
  an import, static imports and wildcards can leave gaps. A bare CR, a raw
  Unicode escape or parser recovery can hide another declaration. Withhold
  links into that package, or all links if the package is unknown.
  A Java file can use a type without an import. Preserve the source and
  location of a qualified type, annotation or possible qualified receiver.
  A simple name can also match a declaration in another file of the same
  package. Keep this possibility open when a gap can hide the declaration.
  These sites limit the proof of absence. They supply no proven edge.
  Only a direct module `forbidden_dependency` can use this inventory.
  A proven violation suffices for FAIL. A relevant gap blocks PASS.
- Reuse only the Cargo member names that Cargo confirmed during this discovery.
  A live Explorer connection keeps one coverage summary for its current
  immutable Base and Code store pair. Each query gets its own gaps. Input
  validation, snapshot handles, paging and store leases keep their owners.

## Alternatives and limits

Separate language tables would require coordinated edits for each new
capability. A dynamic registry would hide typed call sites. A Java compiler
would answer a broader question at extra cost. A name can denote a value
or a type. Syntax alone cannot choose between them. The rule checks written
imports and withholds PASS for possible references. It cannot prove the
absence of runtime calls.
An edit can still require collection of the entire project. Revisit reuse
if store contents can change under an existing key.

## Checks

Use the independent rule matrix in `rule_catalog_tests.rs`, the linked and
incomplete replies in `producer_tests.rs` and `test_cli_java_imports.py`.
`join_tests.rs` reverses two parts with different coverage.
`project_detect_tests.rs` changes a workspace between passes.
`test_fingerprint_freshness_ttl.py` changes a source between queries.
`test_mcp_httpx.py` compares all test names with the Python syntax tree.
`nested_call_tests.rs` checks imported names, member calls and built-ins
with and without the Code index.
