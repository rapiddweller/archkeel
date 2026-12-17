# AD-4430: Parse Dart with the published grammar crate

**Status.** Owner decision, 17 December 2026. **Owner:** Alexander Kell.
Supersedes [AD-342](ad-342-the-dart-grammar-is-vendored-from-the-python-release-and-gated-by-a-test-of-its-bytes.md).
Applies [AD-3245](ad-3245-evaluate-existing-tools-before-building-generic-capability.md) and the
owner goal of [AD-4407](ad-4407-evaluate-resolvers-for-code-navigation.md): a collector uses an
external library and does not keep its own copy.

## Decision

1. The Dart collector parses with the crates.io crate `tree-sitter-dart`, pinned to `=0.3.0`
   (MIT, <https://github.com/nielsenko/tree-sitter-dart>, ABI 15). The workspace keeps one
   `tree-sitter` 0.25.
2. The crate `archkeel-dart-grammar` is deleted: 7.4 MB of vendored C, the byte-hash gate, the
   only `unsafe` exception of the workspace and its component in the contract. The parity tool
   `tools/dart_grammar_parity.py` and the PyPI pins `tree-sitter` and `tree-sitter-dart` go too.
3. Rule `EXTERNAL-TREE-SITTER-DART` keeps the crate in the Dart collector. `deny.toml` lets only
   `archkeel-dart-collector` depend on it. The rules `EXTERNAL-CC` and
   `EXTERNAL-TREE-SITTER-LANGUAGE` are removed: no workspace source imports `cc` or
   `tree_sitter_language` now, and a rule whose dependency matches no import is UNKNOWN (AD-1048).
4. The collector reads the tree shape of the crate. Changed kinds: `class_declaration`,
   `enum_entry`, `member_declaration` around a class member, `type` around a type name,
   `initialized_variable_declaration`, `top_level_variable_declaration`, and a configuration URI
   without `configuration_uri_condition`.
5. **The operation anchor stays the same.** An approval binds the anchor of a runtime site, and the
   anchor hashes the enclosing items and the expression text. The collector writes fixed labels
   for the items (`item_label` in `parse.rs`), not the node kinds of the grammar. The labels are
   the words of the first native release. A mixin and a factory constructor get no label, as
   before. A top-level variable list bounds its expression, as before.

## Owner decision

The architect approved the contract changes in the review of #2878 on 17 December 2026:

- the new rule `EXTERNAL-TREE-SITTER-DART`;
- the removal of the rules `EXTERNAL-CC` and `EXTERNAL-TREE-SITTER-LANGUAGE`;
- the removal of the architect-owned component `native-dart-grammar` and the `requires` entry of
  `native-dart` on it.

The `decided_by` values do not change.

## AD-3245 answers

| Question | Answer |
| --- | --- |
| Does an established deterministic implementation exist? | Yes. `tree-sitter-dart` on crates.io, pinned, MIT, 1.5 million downloads of 0.2.0. Same ABI 15 as the vendored parser. |
| Can it remove our own code completely? | Yes. The grammar crate, its build script, its vendored C, its tests, the parity tool and two PyPI pins are deleted. The collector keeps its tree reader: no crate gives Dart directives and declarations as typed facts. |
| Does it keep the guarantees? | Yes, measured below. Same facts on 357 of 366 packages. The other 9 only gain evidence. An error or missing node is still a named gap. The anchors of approvals do not change. |
| Is the total cost lower? | Yes. No C build of our own, no hash table to update, no parity tool, no Python grammar wheel in the dev environment. A grammar update is a one-line pin change with the reply comparison below. |

## Measured (Apple M5 Pro, release build)

Parse errors (files with an error or missing node):

| Corpus | Files | Vendored 0.1.0 | Crate 0.3.0 |
| --- | ---: | ---: | ---: |
| Repository fixtures | 143 | 0 | 0 |
| flutter/samples | 482 | 0 | 0 |
| dart-lang/args | 25 | 0 | 0 |
| Flutter 3.44.8 packages | 2,868 | 0 | 0 |
| Local pub cache and Dart SDK libraries | 17,430 | 20 | 4 |

The 4 files of the crate also fail with the vendored parser. One of the 16 files that the crate
now parses is the SDK library `_http/http_headers.dart`. Total parse time is equal or lower
(17.6 s against 16.3 s on the largest corpus).

Collector reply (`typed_reply`, all sections, gaps and evidence, without the code digest) on
366 Dart packages with a `pubspec.yaml` (the corpora above):

- 357 replies are byte-identical.
- 6 replies only add class fields: 1,226 `external` fields, for example the FFI struct field
  `@Uint32() external int data1;`. The vendored grammar dropped them. No field is lost.
- 3 replies (`_fe_analyzer_shared` 72, 95, 96) parse 3 to 6 more files. Their syntax gaps and the
  gaps of the imports that point to them go away. The facts of these files appear. An extension
  type in them is a named `UnsupportedDeclaration` gap, as in any other file.
- A sample with a mirror call inside each kind of item (top-level function, getter, setter,
  closure, local function, constructor, factory, operator, method, static method, mixin,
  extension, extension type, enum, field initializer) gives the same 54 anchors and digests.

## Counter-examples

- A tree without an error can still be wrong. The 16 files that now parse are SDK test data that
  the Dart analyzer accepts. Their new facts are classes, fields and imports that the source
  writes.
- A new label would void each approval inside the labelled item. The unit test
  `the_anchor_item_keeps_the_labels_of_the_first_native_release` pins the labels.
- A lost field can hide a member rule. The comparison found 0 lost fields in all 366 replies.

## Limits

- The anchor of an operation in a mixin or a factory constructor does not name that item. This was
  true before. A change needs its own decision, because it voids existing approvals.
- A new grammar release can change the tree. The pin is exact. An update repeats the reply
  comparison on a Dart corpus in the same change.
