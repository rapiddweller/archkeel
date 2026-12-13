# Native TypeScript compiler acceptance

Run `make tsrs-compiler-check` at the repository root. To inspect one project,
give its absolute path. The default mode is `--code-index`.

```sh
cd src/native
cargo run --release --locked --manifest-path ../../tools/tsrs-facts/Cargo.toml \
  -- /path/to/project --code-index --test tests/example.test.ts
```

The pinned tsrs crates read the project's `tsconfig.json` and embedded
TypeScript libraries. Use `--tsconfig relative/path.json` to select another
project file. The compiler selects files in configuration order. Each
`--test` adds a test that the project can exclude. Paths are relative to
the project root. Compiler reads use the ArchKeel snapshot limits.

Each process emits one JSON document. The document includes measured inputs,
imports, runtime effects, declarations, diagnostics and gaps. Code indexing
adds calls and their known targets. Use `--verification` for the verification
inventory or `--exports` for the public surface. An unresolved call has no
proven target. A successful process can still report incomplete evidence.

The [Zod configuration](tests/zod/README.md) must fail in all three modes.
Removed compiler options stop the run before publication. The command never
rewrites a project or retries with different options.

This tool does not publish an ArchKeel index. The installed collector keeps
its current compiler until the native provider passes release acceptance.
