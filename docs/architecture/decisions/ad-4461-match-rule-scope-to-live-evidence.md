# AD-4461 Match rule scope to live evidence

**Status.** Accepted. Owner decision of 2026-12-23. Amends [AD-4453](ad-4453-return-typed-syntax-replies.md).
The evidence budget in [AD-4454](ad-4454-budget-evidence-collection-by-consumer-and-cost.md) applies.

## Reason

The language tables mixed three questions. Can a producer supply a fact?
Did this scan collect it? Does the rule need it? Java already read import
directives. A dependency rule could use some of them without a compiler.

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
- Python has five default construct checks. A profile alone cannot prove
  selector coverage. Model reads that evidence from the validated reply.
- A Rust source import can name a symbol even when the compiler did not
  run. Keep that observation. Boundary checks still require the compiler
  bindings in [AD-3426](ad-3426-one-path-for-the-compiler-evidence-of-a-rust-scan.md).
  Missing bindings leave these checks open. Layout checks can still decide.
- Core selects file size limits in one place. The collection key must
  cover the same inputs that the scan measures.
- For explicit Java roots, collect direct imports during the syntax pass.
  Keep each intact site, including sites in a file with other syntax errors.
  A link requires a unique top-level declaration. Its qualified name, the
  import and the file module must match exactly. Keep other names unresolved.
  Use the grammar identifiers for package names. Spaces and comments inside
  an import, static imports and wildcards can leave gaps. Parser recovery,
  or an escape or a CR that can change a token (amendment below), can hide
  another declaration. Withhold links into that package, or all links if
  the package is unknown.
  A Java file can use a type without an import. Preserve the source and
  location of a qualified type, annotation or possible qualified receiver.
  A simple name can also match a declaration in another file of the same
  package. Keep this possibility open when a gap can hide the declaration.
  These sites limit the proof of absence. They supply no proven edge.
  Only a direct module `forbidden_dependency` can use this inventory.
  A proven violation suffices for FAIL. A relevant gap blocks PASS.
  The grammar visits imports and references even when the symbol inventory
  cannot represent a declaration or its owner. Mark that limit with the
  [symbol effect](ad-1118-a-file-outside-the-scan-that-withholds-symbols-is-named-by-a-symbols-gap.md).
  Keep parser recovery and an unreadable package unscoped.
- Check declarations across the selected Java parts before each reply
  enters Admission. Keep one selected file owner. Bind the other inputs
  used for this check as resolution inputs. A declaration in another
  part can invalidate a link or prevent proof of absence. It cannot
  establish a new link. An unexamined file can still contain the target
  of a simple name. Preserve the site with the existing source gap.
  A shared inventory uses one bounded collection and one Git listing.
- Reuse only the Cargo member names that Cargo confirmed during this discovery.

## Amendment: only an escape or a CR that can change a token hides a package

Javac translates each Unicode escape before it reads tokens (JLS 3.3). It
ends a line at a CR alone (JLS 3.4). The grammar does neither. Before this
amendment, any `\u` or CR alone in a file withheld the links into its whole
package. On jsoup, 25 of 216 files have one, most of them in tests. So 1,637
of 1,784 import sites stayed unresolved.

Now the grammar gives the place of the character. Up to the first escape or
CR that can change a token or a later escape, the grammar and javac read the
same tokens. So the place of that character is exact. These characters count:

| Place | Escaped character that counts | CR alone |
|---|---|---|
| Code | each one | no: the grammar reads it as space |
| Line comment | LF, CR: they end the comment; `\` | yes |
| Block comment | `*`, `/`: they can write `*/`; `\` | no |
| String literal or text block | `"`, `\`, LF, CR | yes |
| Character literal | `'`, `\`, LF, CR | yes |

A backslash starts an escape only after an even number of backslashes.
Javac counts an escaped backslash in that number, so `\u005c\\u000a` in a
comment is a live line feed. So `\` counts at each place. A malformed
escape stops javac, so it counts. A text block accepts a line
end, so the rule is stricter than javac there, never weaker. Other escapes,
for example `\u00e9` in a string or a comment, change no token.

Limit: an escape that counts still withholds the links into the whole
package. A file-exact limit needs the gap to name the hidden range.

Checks: `escapes_tests.rs` holds the counter-examples for each place. In
`test_cli_java_imports.py`, an escaped `*/` in a block comment and
`\u005c\\u000a` or `\u005c\\u002a/` in a comment keep UNKNOWN; `\u00e9` in a comment or a string of the imported package gives
FAIL. `\u0041` in a comment before an allowed import gives PASS. Javac
reads the same imports in each fixture. On jsoup at `5e3c284` and
`rd-lib-common` at `9aa5de8`, no file has such a character.

## Alternatives and limits

Separate language tables would require coordinated edits for each new
capability. A dynamic registry would hide typed call sites. A Java compiler
would answer a broader question at extra cost. A name can denote a value
or a type. Syntax alone cannot choose between them. The rule checks written
imports and withholds PASS for possible references. It cannot prove the
absence of runtime calls.

A Unicode escape in another file of the package can hide a class with the name of a top package;
`javac` then reads a type written in full as a nested class, and ArchKeel can give a wrong FAIL
(#3188). This is a known limit.

## Checks

Use the independent rule matrix in `rule_catalog_tests.rs`, the linked and
incomplete replies in `producer_tests.rs` and `test_cli_java_imports.py`.
`join_tests.rs` reverses two parts with different coverage.
`test_cli_java_parts.py` checks ambiguity, absence and independent rules
in both part orders.
`project_detect_tests.rs` changes a workspace between passes.

## Amendment: written types and component rules (#3118)

An import of a member type, a static import and a type written in full now
link to the top-level type that they name. The link needs one selected file
that declares the name, and no gap in the package that can hide a second one.
A type written in full needs more: no import on demand in the file, and no
name of the file or project type that is equal to the first part of the
written name (JLS 6.4.2). An expression gets no link, because a variable
can hide the package. A file with a parse error, or with an escape or a CR
that can hide code, gets no such link: the name can lie in a comment, or
the hidden code can declare a type that hides the package.

A link can add a FAIL. It never removes a gap. The written type can inherit
the member that the name selects. Example: `C extends shop.b.B`, and `Part`
is a member type of `B`. `shop.c.C.Part` in `A` then depends on `shop.b.B`,
and no text in `A` shows it. The first version of this change removed the gap
together with the link and gave PASS for such a use. The review found it.
A later step can close a gap only with a proof that the type itself declares
the member.

`complete_requires`, `interface_boundary`, `sibling_isolation` and
`no_component_cycles` accept a scan that reads direct imports only. A written
import can break them, so FAIL is possible. Such a scan proves no closure, so
they stay UNKNOWN without a violation. A `required` grant without an observed
use is UNKNOWN too. Core and Eval decide this by the evidence class, not by
the language.

Limit: a library supertype can hold a member type with the name of the first
package part, for example a type `com`. The scan does not see it, and the link
is then wrong. No such case is in jsoup or `rd-lib-common`.
