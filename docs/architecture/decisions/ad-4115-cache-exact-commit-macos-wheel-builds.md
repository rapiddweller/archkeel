# AD-4115 Cache exact-commit macOS wheel builds

The macOS wheel job restores and saves the Cargo registry, Git sources and target directory.
The job still runs `make native-wheel`. Cargo checks the checkout and builds the release core.
The job checks and installs the new wheel and runs the installed-wheel tests.

The key uses the runner architecture, image version, checked-out commit and tag references.
The commit covers the Cargo lockfile, toolchain, native tree and external native digest inputs.
Tag references cover the version that hatch-vcs derives from Git. There is no prefix fallback.
The exact-commit key does not share compiled artifacts between different commits.
The cache does not include a wheel. A miss builds from source.

Run 49882847649 took 17:18 on the runner. Checkout took 26 seconds, Studio 1:26,
the wheel step 10:05, and the installed-wheel workflow 5:00.
The wheel build command took 9:23, but its log hides fetch, compilation and packaging.
Rust setup took about 9 seconds in the Studio step. The wheel step installed
`cargo-auditable` in 17 seconds, ran Twine in 2 seconds and wheel tests in 22 seconds.
The separate installed-wheel smoke test took 5 seconds.
The job restored no Cargo cache.

On an exact-commit cache hit, the target is to save 2–6 minutes. This is an estimate,
not a measurement. Cache transfer, Cargo invalidation and runner variance can erase it.
The first hosted run warms the cache. A second hosted run must measure the result,
confirm cache use and verify the installed wheel. Compare three interleaved runs before
claiming a performance gain. Remove the cache if the measured gain is below 10%.

We reject a prefix fallback because it can restore a binary from another source tree.
We reject a separate Studio build cache because the job builds its assets once.
The workflow tests and `make ci-pr-static` check the local change.
