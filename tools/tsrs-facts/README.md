# Native TypeScript signature check

Run `make tsrs-compiler-check` from the repository root. To inspect a small,
isolated project, use the native toolchain and give the absolute project path.

```sh
cd src/native
cargo run --release --locked --manifest-path ../../tools/tsrs-facts/Cargo.toml \
  -- /path/to/project
```

The check loads regular files except `.git` through the ArchKeel snapshot
limits. It rejects links. The compiler sees an in-memory project at `/work`
and embedded TypeScript libraries. Its default input is `tsconfig.json`.
For a separate comparison, append `--comparison-config /path/to/options.json`.
The compiler reads this file as `/work/__tsrs_comparison__.json`. Relative
paths start at the project root. Both runs leave the project unchanged.

The JSON output counts configured non-declaration source files and call
and constructor sites. Each site has a call span and an optional signature
declaration. Offsets are zero-based UTF-8 bytes in compiler source text,
with an exclusive end. Configuration errors stop publication.

This development check measures signature binding. It does not certify
type correctness, identify the executed implementation or publish an ArchKeel
index. An unsupported original configuration blocks the compiler change,
even when the comparison run succeeds.
