# Add a language to ArchKeel

Start with one declaration that you can follow from a source file to Studio.
A parser test proves that the grammar reads the file. It cannot prove that
the installed Core publishes the declaration or that a rule can use it.

## Follow a Dart class

From the repository root, use an installed ArchKeel wheel that includes Dart.
Copy the fixture to its own Git repository so the scan sees only the shop.

```sh
shop=$(mktemp -d)
cp -R fixtures/G-dart/. "$shop/"
git -C "$shop" init -q
git -C "$shop" add .
git -C "$shop" -c user.name=Example -c user.email=example@example.invalid commit -qm fixture
(cd "$shop" && archkeel validate --summary)
archkeel studio "$shop"
```

Open `shop.domain.entities` in Explore. Find `OrderDraft` at
[entities.dart line 24](../fixtures/G-dart/lib/domain/entities.dart#L24).
Open **Members** and find `place` at line 27. The
[facade](../fixtures/G-dart/lib/domain/domain.dart) exports only `Order` and
`OrderLine` from this file. Studio can show all three classes. Eval checks
the commitments in the contract. Visibility in Studio grants no access.

### Verify the boundary

In the temporary copy, add this line beside the imports in
`lib/presentation/order_page.dart`.

```dart
import 'package:shop/domain/entities.dart' show OrderDraft;
```

Run `(cd "$shop" && archkeel validate --summary)` again. The unchanged
fixture passes all 12 rules. With this import, 10 pass and two fail.
`INTERFACE-BOUNDARY` reports that Domain has not published `OrderDraft`.
`REQUIRES-COMPLETE` reports that Presentation has no permission to use this
port. Remove the added line to restore the baseline. The class was present
in both scans. Only the dependency changed.

### Trace a missing symbol

If the class is missing, follow these checkpoints in order.

1. [Dart](../src/engine/collection/collectors/dart/src/symbols.rs) emits a
   `SymbolFact::Class` with its module, definition ID and source evidence.
   [Runner](../src/engine/collection/runner/src/lib.rs) checks the request
   and reply, runs Admission and the registered claims, then binds the inputs.
2. [Report](../src/engine/report/src/explorer.rs) projects `Section::Symbols`
   when Explorer requests it. [Base](../src/engine/report/src/base_store/symbol_rows.rs)
   needs a qualified name and a nonempty module to write the definition.
   Check its parent and declaration evidence before debugging the UI.
3. [Explorer](../src/archkeel/explorer/map/views.py) serves the module through
   `GET /api/v1/map?parent=module%3Ashop.domain.entities&view=contents`.
   Inspect `items` for `shop.domain.entities.OrderDraft` and its
   `declaration_evidence`. [Studio](../src/studio/src/whiteboard/StructureInventory.tsx)
   presents the items and opens the members of a type.

## Connect a new collector

- Register the crate in [Cargo](../src/engine/Cargo.toml). Obtain approval for
  its exact parser dependencies in the [contract](../.archkeel.json) and
  [dependency policy](../src/engine/deny.toml). Keep the grammar independent.
- Add the [language](../src/engine/facts/src/language.rs),
  [profile](../src/engine/facts/src/envelope_vocab.rs),
  [resolver](../src/engine/facts/src/request.rs) and
  [capabilities](../src/engine/facts/src/profile_traits.rs). Map the profile to
  its language. The profile vocabulary supplies the discovery list and the
  catalog order. Check protocol and schema compatibility. Distinguish an
  absent stream from a complete empty one.
- Link the crate in [Runner](../src/engine/collection/runner/Cargo.toml).
  Wire explicit roots, settings, [detection](../src/engine/collection/runner/src/project_detect.rs)
  where supported, and [production](../src/engine/collection/runner/src/producers/mod.rs).
  Preserve source limits, provenance, claim checks and live binding. Keep
  process permissions in Runner. Reject a changed input before publication.
- Repeat the example with the candidate wheel and a new fixture. Check a
  duplicate name in another file, a broken file, an unresolved call and a
  mixed project. Verify that a missing comparison capability holds the affected
  rule open while an independent structural rule still evaluates.

## Implement the linked producer

Use [Dart](../src/engine/collection/runner/src/producers/dart.rs) as an example.
Create `producers/<language>.rs` and implement the private
[`Producer` trait](../src/engine/collection/runner/src/producers/interface.rs).
Declare the module in [producers/mod.rs](../src/engine/collection/runner/src/producers/mod.rs).
Use `mod dart;` for a private module or `pub(crate) mod dart;` if another Runner
module needs it. Keep the parser and the prepared inputs private.
If the language needs a new scan key, register it in
[settings](../src/engine/collection/runner/src/producers/settings.rs)
and validate its value in the language module. Test a valid setting and a
setting applied to the wrong profile.

Extend the exhaustive matches in `producers/mod.rs` for the new FACTS profile
and its `Ready` variant. Follow the existing Dart arms for registration, discovery, configuration,
preparation, collection, claim checks and input binding.
Use exhaustive Rust matches. A missing arm then gives a compiler error when a
profile is added. Do not generate the module list or the selection code with
a macro. Keep the generic Runner outside `producers/` free of language branches.

| Item | What to provide |
| --- | --- |
| `Detection` | Use `()` for stateless detection. Keep any shared discovery state local to one scan. |
| `REGISTRATION`, `detect` | Keep the defaults for explicit roots. For discovery, set `manifests` and `priority`. Declare only the claims the producer can supply. |
| `configure`, `version` | Construct the typed resolver and select a compatible request protocol. |
| `entry_points`, `REGISTRATION.tests` | Supply entry point evidence when available. Register a test source selector only if the collector supplies one. |
| `Prepared` | Carry the inputs needed by `collect` in the matching `Ready` variant. Dart uses `()`. |
| `Plan::code_index` | Supply the typed resolver with navigation inputs when needed. Preserve the difference between an empty inventory and a missing inventory. |
| `collect` | Convert the request, use prepared inputs and return observations or a collector failure. Keep parser nodes private. |
| `check` | Check the additional claims that the producer can verify after common Admission. |
| `bind` | Verify live inputs before publication. An imported reply cannot use this step to gain live trust. |

Return `Observations::new(reply, windows, source_calls)` at the producer
boundary. Source coverage comes from the measured scope in the reply.
`Ready::collect` checks ambiguity and unread inputs before publishing
`ScopeStates`. Keep the raw wire reply available for the comparison harness.
A missing worker answer is a coverage gap. An examined site with no target
is still an observation. Neither permits inventing a link.

For a syntax inventory, follow [Java](../src/engine/collection/collectors/java/src/lib.rs).
Implement [`SyntaxSettings`](../src/engine/facts/src/request/syntax.rs) for the typed request
settings. A new syntax profile must answer `code_index()`. When it is true, the shared inventory
publishes the written calls.
Runner and the [shared inventory](../src/engine/collection/syntax-inventory/src/lib.rs)
use the same extension. Runner lists Git candidates. The inventory reads files in
scope through Source and calls the supplied parser. Set the import evidence in
[`Language`](../src/engine/facts/src/language.rs). Use `ImportEvidence::None`
until the collector supplies an inventory. Check the independent rule catalog
expectations and a real scan with missing evidence.

If the crate exposes test features, set `REGISTRATION.features` and include the crate
in the linked build check. Exercise a mismatched profile and a changed file.
A wrong profile must fail before it can select another producer's checks.
Keep source-only requests on the existing
`EvidenceFacts` path. Run the Runner and wire tests from `src/engine` with
`cargo test --locked --lib -p archkeel-runner -p archkeel-wire`.

### Check the registration

Build the Runner with the new FACTS profile. Rust checks every exhaustive
match in the registry. Run the FACTS tests. They compare the output schema
with `Profile::ALL`, including linked profiles that reject replay.
Run the fixture through the installed Core and
inspect its profile, declaration and source link in Studio. Change a source
file and verify that the old link is rejected.

Run the repository self-check with compiler facts. Inspect the Runner
contract, the collector operations it may call and both cycle rules.
Review the diff for language branches outside the producer modules.
The contract checks component access. It cannot certify the location
of every enum variant reference inside a component.

## Decide when to extend Model and Eval

Existing symbol and location facts can populate the inventory without a new
rule. The typed language in `AnalysisCapabilities` selects supported
signature comparisons. An inventory-only profile needs no Eval edit.
Add a Model relationship only when the evidence supports it. For a new
comparison in Eval, specify the required facts and show a positive case,
a violation and missing evidence. For example, an unresolved call can still
appear in the inventory. It cannot prove the absence of a forbidden dependency.
A file-size check on the same file can still reach a decision.

## Repeat the Studio check with Java and Kotlin

Use a separate Git project for each language. Start with this `archkeel.toml`.

```toml
[scan]
language = "java"
roots = ["src"]
namespace = "shop"
```

Add `src/Orders.java` and commit both files.

```java
package shop;
class PaymentService {
    void execute() {}
}
```

For Kotlin use `language = "kotlin"` and `src/Orders.kt`.

```kotlin
package shop
class PaymentService {
    fun execute() {}
}
```

Run `archkeel studio .` with a wheel containing these profiles. In both
projects look for `shop.Orders.PaymentService.execute` on line 3. The module
comes from the configured namespace and relative file path. It makes no
claim about JVM package resolution. Neither example needs a project build.
The [HTTP test](../tests/test_explorer_jvm_symbols.py) supplies a file limit,
checks both links, then deletes the file and expects HTTP 409.

The syntax profiles publish each named type, method and constructor, also in nested types
([AD-4465](architecture/decisions/ad-4465-publish-written-jvm-calls.md)).
Kotlin also publishes top-level functions. Fields, properties and enum entries keep a gap or stay
out, so member coverage remains partial.
For the code index, both profiles publish written calls without targets. A call names the
published method or function around it. Calls change no rule verdict.
Runtime windows and call targets are unsupported. A file limit can pass
while both runtime checks stay unknown. Neither profile accepts replay
through protocol 15. Without explicit roots, ArchKeel detects the standard
Maven and Gradle layout (#3038). Scripts and cross-language resolution are
outside this example.

Java also supplies [direct imports](architecture/decisions/ad-4461-match-rule-scope-to-live-evidence.md)
for `forbidden_dependency` with a module
target, no symbol and no indirect paths, and for `complete_requires`,
`interface_boundary`, `sibling_isolation` and `no_component_cycles`.
These four rules give FAIL or UNKNOWN, never PASS, because the scan does
not prove that it sees every dependency. A written import must match a unique
top-level declaration whose package and name match its file module. An import
of a member type and a static import count as an import of that top-level
type, and keep their gap, because a supertype can declare the member.
Wildcards on a package and unresolved names leave gaps. Comments or spaces inside
an import can prevent a match. The parser reads package declarations by
identifier. If a gap can hide a second declaration in the target package,
the import stays unresolved. An intact forbidden import proves FAIL even
if another site is unknown.

An unsupported symbol, such as a method of an anonymous class, keeps its gap and
location. The parser still visits the imports and references in that file.
The gap affects checks that need the symbol. Parser recovery can leave
the whole scope unknown.

Java code can name a type without an import. For example,
`new shop.stock.Stock()` depends on `Stock` and keeps a located gap.
This link needs a place where only a type can stand. It also needs that no import on demand, no name of
the file and no project type can hide the package `shop`, and that the
parser read the whole file as `javac` does. A qualified
expression such as `shop.stock.Stock.create()` gives a located gap,
because a variable can hide the package. A simple name such as
`Stock` can also refer to a declaration in another file of the same
package. A system scan checks written names across its Java parts.
Only a unique match in the importing part can prove a local link.
A duplicate name or an incomplete target package can prevent that link.
If Java files remain outside the selection, a simple name can still
refer to one of them. These observations can make the direct rule UNKNOWN.
Comments and strings do not count as uses. The parser does not prove
type bindings or runtime calls. See `unknowns` in MCP for the written
site and `relations` for imports, even without a dependency rule.
