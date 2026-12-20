# AD-4455: Generate third-party notices for native wheels

**Status.** Accepted. Owner decision of 2026-12-20.

**Problem.** The Rust dependency inventory in a wheel does not contain license and notice text.

**Decision.** The wheel build generates `archkeel/THIRD_PARTY_NOTICES` with the pinned cargo-about
tool. Cargo-about reads the locked graph of `archkeel-core` for the supported wheel targets.
The notices include crates used only for the build. They exclude test dependencies.
Keep upstream text where the tool can read it. Use checksum-pinned clarifications where the
tool needs an explicit path. The build reuses the wheel target list from `src/engine/deny.toml`.
The Studio license file keeps the EPL text for `elkjs`. The wheel-level notice gives its source URL.

The normal build writes the notice file next to the core. For a prebuilt core, supply that file
next to the binary. The hook refuses a wheel without the file.

**Rejected.** Use the SBOM as the notice file. It has crate identities and license expressions,
but no license text. Write a generator. Cargo-about already renders a dependency graph as text.

**Limit.** Cargo-about can use standard SPDX text when it cannot identify text in the dependency.
The output marks each such section. The owner checks the texts before release.

**Verification.** `make native-wheel` checks the wheel member, selected upstream notices, and
the four source links. The prebuilt-core tests check that Hatch bundles the supplied file
and refuses the wheel when it is missing.
