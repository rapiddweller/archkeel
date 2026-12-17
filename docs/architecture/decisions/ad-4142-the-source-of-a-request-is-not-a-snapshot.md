# AD-4142: The source of a request is not a snapshot

Status: Proposed by the author of #2812

## Decision

"Snapshot" names one thing: the stored result of one run in the Explorer (`src/archkeel/explorer/snapshot`).

1. The rooted file reader of `archkeel-source` is `SourceTree` (it was `Snapshot`).
2. The identity of the source in a collection request is `SourceInput` (it was `facts::request::Snapshot`).
   Its wire field is `source` (it was `snapshot`). It still holds `root`, `git_head` and `dirty`.
3. The request versions that name the field `source` are 16.0.0, 17.0.0, 18.0.0 and 19.0.0.
   They replace 3.0.0, 8.0.0, 9.0.0 and 10.0.0 one for one. Each keeps its meaning:
   external collector, built-in collector, test-source scope and Python settings.
4. A request that states a retired version is refused with the version to send instead.
   `RetiredVersion` lists them. There is no alias, no shim and no silent acceptance.
   The check reads `protocol_version` first, so the key order of the frame does not change the refusal.

## Reason

A reader that checks containment and digests, a wire identity and a stored run result are three concepts.
One word for all three hides which one a message means.
The wire field is the only one with an outside reader: an external collector in `collector_argv`.
A new version is the way that the protocol states a change of its fields.

## Also changed

The core frame embeds the request in `self_test.collect.request`. Its schema copy
(`schema/archkeel-core-frame-2.schema.json`) follows the request schema. The shell readers
(`exchange/core_binding.py`, `exchange/core_trojan_horses.py`, `tools/release_system.py`) read `source`.

## Not changed

- The reply `source` block, the 15.0.0 reply and the core frame keep their versions.
- Gap reasons and error texts that say "snapshot" (for example `Resolver symlink outside snapshot`) keep their text.
  They are stored in frames. A change of text is a separate decision.
- `verification_wire::Snapshot` (the private report revision input), `Coverage.snapshot`, `ScopedCoverage.snapshot`
  and `ContractState.snapshot` keep their names. They are not the source reader or the request identity.

## Check

`a_request_with_a_retired_version_is_refused_with_the_version_to_send` and `tests/test_native_versions.py`.
