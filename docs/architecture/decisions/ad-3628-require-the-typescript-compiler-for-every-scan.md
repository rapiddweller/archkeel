# AD-3628: Require the TypeScript compiler for every scan

**Status.** Proposed for 5.0.

A separate parser and resolver could miss files inherited from a package
or bind an import differently from the code index. Replace the TypeScript
parser of AD-320 and the optional compiler path of AD-3420. Keep operator
consent and the choice of exported declarations.

One compiler program reads configuration, selects sources and resolves
references. ArchKeel sets the repository boundary, records coverage and
supplies the input bytes through the snapshot reader. The reader enforces
file and scan limits before parsing. ArchKeel checks the returned digests.
It uses compiler syntax and symbols to record written routes and runtime
limits. The code index adds tests from Git.
A missing toolchain or an invalid configuration stops publication.

Check [input limits](../../../src/native/typescript/src/collect_tests.rs),
[project selection](../../../src/native/typescript/provider/provider.test.cjs)
and [operator consent](../../../tests/test_cli_typescript_declarations.py).
