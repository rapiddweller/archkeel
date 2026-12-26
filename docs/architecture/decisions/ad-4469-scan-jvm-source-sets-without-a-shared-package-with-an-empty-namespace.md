# AD-4469: Scan JVM source sets without a shared package with an empty namespace

Status: accepted by the lead on 2026-12-25, after the check that such a rule is no silent PASS (#3082).

## Decision

A detected Maven or Gradle project takes as its namespace the package directory that every
production source shares, and each root moves down to it. When the sources share no package
directory, the source set folders (`src/main/java`, `src/demo/java`) stay the roots, with an empty
namespace, as Python import roots do. Module names are the package names in both cases.

Python, Java and Kotlin permit an empty namespace. The other languages keep a required namespace.
The rule has one place: the request check in Facts (`Request::validate`, with the crate-private
`Language::open_namespace`). The runner passes an empty `scan.namespace` on and refuses only a
malformed one.

## Reason

`rapiddweller-benerator-ce` has a demo set `src/demo/java/shop` beside
`src/main/java/com/rapiddweller`. Explorer and the MCP server refused the whole project, also the
first definition.

An empty namespace does not make a library import internal. With an empty namespace, Model counts
an import only when it resolves to a project file (`Resolved::Local`, AD-3432). The Java and Kotlin
inventories resolve an import only to the one project file that declares it. An unresolved import
keeps its gap.

## Limits

An empty namespace holds every module. So two Eval checks find nothing in such a scan:

- contract hygiene "the reference is outside the namespace" (`hygiene_refs::namespace`);
- the cause `OutsideNamespace` of a held reference (`proof::outside_namespace`).

A rule that names a package that the project does not hold is not a silent PASS. It reads UNKNOWN
with "the rule selects no module". This holds for a typing error (`org.shpo`) and for a library
package (`org.slf4j`). Python with an empty namespace showed the same result before this change.

A declared `namespace = ""` for Java or Kotlin in `archkeel.toml` is accepted by the same rule.
Production Java and Kotlin sources together still refuse as an ambiguous layout.

A folder with Kotlin sources and a Java source set without a shared package had one part, because
the Java side was refused. Now both sides scan, so the folder has two parts, `folder:kotlin` and
`folder:java` (the existing rule for a folder with two languages). The definitions of the Kotlin
side keep their `DECL` ids, but their element ids change with the part name. kotlinpoet shows this:
3,129 definitions move from `kotlinpoet` to `kotlinpoet:kotlin`, and 49 Java test definitions are new.

## Rejected alternatives

- One scope for each top package: the call links and imports between the packages break apart.
- One namespace for each source set: a scan has one namespace.
- The refusal: the user gets no answer at all.

## Tests

- `jvm_layout_tests.rs`: `sources_without_one_shared_package_keep_their_source_sets_as_roots`
  (Java with a demo set, Kotlin).
- `facts` `lib_tests.rs`: a Java or Kotlin request accepts an empty namespace; Dart refuses it.
- `runner` `producer_tests.rs`: the `[scan]` settings pass an empty namespace on for each language
  and refuse a malformed one.
- `tests/test_cli_jvm_open_namespace.py`: two top packages in Java. An internal import FAILs, a
  library import is no dependency, and a rule on a typing error or a library package is UNKNOWN.
  Kotlin decides only `limit` rules, so its test checks that the scan runs and that module names
  are package names.
- The same file: a rule that selects only an excluded test package names the left-out side, also
  without a namespace (`test_set_module` in `syntax-inventory`, #3038).
