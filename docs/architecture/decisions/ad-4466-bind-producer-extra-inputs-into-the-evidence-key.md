# AD-4466 Bind producer extra inputs into the evidence key

**Status.** Accepted. The owner approved this change and its contract diff. Part 1 of #3013. Closes the
cause of #3005. Changes one statement of
[AD-4448](ad-4448-keep-source-locations-local-to-each-store.md).

## Reason

The evidence key bound only the Git inventory. A collector also reads
extra inputs beside a listed file. Cargo reads `Cargo.lock` beside each
`Cargo.toml`. The Dart survey reads `.dart_tool/package_config.json`
beside `pubspec.yaml` ([AD-454](ad-454-the-native-dart-import-survey-resolves-one-package-and-names-each-gap.md)).
Git often ignores these files. A change of such a file kept the evidence
and decision keys. `check-identity` and the `scan --store` probe then
served a stale verdict.

## Decision

- Each producer declares its extra input as data in its `Registration`
  (`extra_input`): an `ExtraInput { next_to, above, paths }`. Rust declares
  `Cargo.lock` next to `Cargo.toml`. Dart declares
  `.dart_tool/package_config.json` next to `pubspec.yaml`. The type
  belongs to the source inventory and names no language.
- The runner facade gives the declarations to `snapshot_digests`. The
  source inventory imports no producer. It hashes each declared input in
  the same contained read as the listed files. An absent input has the
  state `missing`, so its creation changes the key too.
- The selected producers bind the states of their extra inputs into
  `ToolchainIdentity.base`. Core puts this part into the evidence key.
  This is the only key place of a lock. The decision and Code keys
  contain the evidence key, so the Rust Code and compiler digests no
  longer repeat the locks.
- A scope without such a producer keeps its keys. The Git inventory
  digest keeps its meaning.
- An extra input below a linked directory, for example a linked
  `.dart_tool`, gets the state `linked-parent:<directory>`. The hash does
  not read through the link, and the snapshot is not refused. A listed
  path below a link stays a refusal.

## Alternatives and limits

Folding the extra inputs into the Git inventory digest would change
the meaning of that digest and an existing test expectation. Hashing
them for every scope would change Python keys after a lock change. A
second list of file names in Core would duplicate producer knowledge.

An ignored file that no producer names stays outside the keys. Part 2 of
#3013 decides that a collector does not read such a file
([AD-564](ad-564-a-gap-states-its-effect-and-holds-only-the-rules-that-read-it.md)).
Python, Dart and the project detection follow this rule. The other
collectors still read the whole tree until their step of #3013.
Since that step, Dart declares each file that its survey looks up by
name (`PACKAGE_INPUTS`): `pubspec.yaml`, `pubspec_overrides.yaml`,
`pubspec.lock`, `package_config.json` and `.packages` too. It declares them
next to `pubspec.yaml` and in each directory at or above a tracked `.dart`
file (`above`). Dart searches from the directory of a script upwards and
takes the first package configuration, so a nested ignored one can map a
package into the scan. A nested `.dart_tool` without a configuration is a
gap of a fresh scan and stays outside the keys; Dart resolves nothing
from it. The Dart survey only checks for the existence of a
configuration in a directory above a nested package that has no
`pubspec.yaml`. These existence checks stay outside the keys.

## Checks

`check_identity_ignored_inputs_tests.rs` changes or creates an ignored `Cargo.lock` and
an ignored `.dart_tool/package_config.json` after a stored Base. These
tests fail on the code before this change and pass with it. The same file shows that
an ignored file that no producer names keeps the stored identity.
`source_inventory_tests.rs` checks the Base part for Rust and Dart scopes,
the Python control, nested packages and a linked `.dart_tool`.
