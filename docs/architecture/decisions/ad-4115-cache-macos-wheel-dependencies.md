# AD-4115 Cache macOS wheel dependencies

The macOS wheel job uses `Swatinem/rust-cache` v2.9.3, pinned by commit.
The action saves the Cargo registry, Git sources and dependency artifacts.
It removes workspace artifacts before saving. The job also runs `cargo clean --workspace --locked`
for the dev and release profiles after restore. This protects the build if a cache unexpectedly
contains workspace artifacts.
The job still runs `make native-wheel`. It builds the release core, checks and installs the
new wheel, and runs the installed-wheel tests.

The action keys the cache on runner OS and architecture, Rust compiler versions, and Rust build
environment variables. The key also includes the runner image version, deployment target, and
`wheel-dev-release-default-features-v1`. The last value names both profiles and default features.
The action hashes the workspace manifests, third-party lockfile entries, toolchain files and Cargo
configuration. It restores a prefix without the lockfile hash when the lockfile changes.
Cargo checks restored dependency artifacts against the current build inputs. The cache holds no wheel.

Run 49882847649 took 17:18 on the runner. Checkout took 26 seconds, Studio 1:26,
the wheel step 10:05, and the installed-wheel workflow 5:00.
The wheel build command took 9:23, but its log hides fetch, compilation and packaging.
Rust setup took about 9 seconds in the Studio step. The wheel step installed
`cargo-auditable` in 17 seconds, ran Twine in 2 seconds and wheel tests in 22 seconds.
The separate installed-wheel smoke test took 5 seconds.
The job restored no Cargo cache.

On a dependency cache hit, the target is to save 2–5 minutes on a new commit. This is an
estimate, not a measurement: the log does not separate dependency compilation from the 9:23 build.
Cache transfer, Cargo invalidation and runner variance can erase it. Run two different commits
with unchanged dependency inputs. Confirm the second restores the cache and compare wheel step
times. Both runs must verify the installed wheel. Compare three interleaved runs before claiming
a performance gain. Remove the cache if the measured gain is below 10%.

The pinned action is an established implementation of dependency cleanup and cache keys.
The repository permits pinned third-party actions. A hand-written cache would duplicate this work.
The action catches cleanup errors, so the explicit workspace clean remains a separate safeguard.
We reject a separate Studio build cache because the job builds its assets once.
The workflow tests and `make ci-pr-static` check the local change.

## Stale binary counterexample

The local probe uses the pinned toolchain and `cargo auditable`. From `src/engine`, set `T` to an
empty temporary directory, then run:

```sh
ARCHKEEL_VERSION=probe-before CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$T/original" \
  cargo auditable build --release --locked -p archkeel-core
cp -R "$T/original" "$T/restored"
CARGO_TARGET_DIR="$T/restored" cargo clean --workspace --release --locked
ARCHKEEL_VERSION=probe-after CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$T/restored" \
  cargo auditable build --release --locked -p archkeel-core
shasum -a 256 "$T/original/release/archkeel-core" "$T/restored/release/archkeel-core"
```

The restored directory deliberately contains workspace artifacts. This tests the explicit clean
against a stronger counterexample than the action's intended dependency-only cache.
The release clean removed 230 files and left no workspace entries in the tested target layout.
The pinned action's cleanup separately retained 163 dependency entries and removed workspace entries.
The rebuild from that cleaned target took 2:06 with the local `sccache` wrapper.
The original binary contained `probe-before`; the rebuilt binary contained `probe-after`.
Their SHA-256 values were `496965c2...682595e` and `1ff9e937...3f42df6`.
The local probe does not measure hosted cache transfer or prove a CI speedup.
