# AD-3420: The project's TypeScript compiler provides TypeScript declaration facts

**Status.** Proposed by the Data owner. The owner approved the scope (D5) on 2026-12-06. It supersedes the clause
"TypeScript: Import level only" of AD-2390, and only that clause. It does not restore the custom TypeScript resolver.

**Problem.** The Studio source is TypeScript, and a snapshot of it holds no symbol. The Inspector cannot show one
real interface of the Studio itself (`fetchMapPage` and `MapResponse`).

**Decision.**
1. Declaration facts of a TypeScript project come from ONE provider: the TypeScript Compiler API of the project's
   own toolchain, run by `native/typescript/provider/provider.cjs`. The native reader stays import level only: it
   states imports, targets and gaps, and no symbol. Each fact class has one provider; there is no second source and no
   fallback to a weaker one.
2. Scope: exported functions (including exported `const` functions), exported interfaces with their fields, type
   aliases, classes and enums (name and place only), and exported constants, with written parameter types, written
   return types, and the type identity of each written type name (declaring file and line, or the package). Out of
   scope: call facts, references, bindings, constructs, member calls. An import is not proof of a call.
3. Written and inferred are different evidence. The provider records the written text and shape in `written` and
   `shape`. When the source writes no return type, it records the compiler's type in `inferred`, never as written.
   A check may decide PASS or FAIL on a written type. An inferred type supports only a check that the contract names
   as compiler-level; otherwise the rule is UNKNOWN. Inferred types need a Facts field and a version (Facts 17 live,
   18 archive) and are not part of the first step.
4. The provider runs only when the repository asks and the operator allows it, in the shape of AD-1130 and AD-1047:
   the repository asks with `[scan] typescript_declarations = true` (a boolean, valid only when `scan.language` is
   `typescript`, default off); the operator allows with one process-environment switch,
   `ARCHKEEL_ALLOW_TYPESCRIPT=1` (the constant `ALLOW_TYPESCRIPT` in `native/collect`; any other value does not
   allow it); the switch is not passed to the child; the child runs with a cleared environment, a timeout of 120
   seconds and an output limit of 64 MiB. The Explorer snapshot key includes the state of the switch and, when it is on, the digest of the `package.json` of the `typescript` package that Node finds from the project folder (the compiler version). Without the
   switch the scan states the cause in its premise ("TypeScript declarations are not provided: ... not allowed by
   the operator") and publishes no symbol.
5. Toolchain discovery: `node` on the `PATH` of the core process; the `typescript` package resolved from the directory
   of the `tsconfig` with the rules of Node (`createRequire` from that directory). The script is shipped as data. The
   wheel ships no Node and no `typescript` package. A project must declare `typescript` (the Studio project:
   `studio/package.json` `devDependencies`).
6. Evidence recorded: compiler version (`Provenance.runtime`), script digest (`Provenance.adapter.code_digest`),
   Node version, `tsconfig` digest, the digest of each measured input file (checked against the core's own digest
   of the same files), the diagnostics counts when asked, and for each type name the declaring file and line.
7. A missing or failing toolchain reports the missing capability and invents nothing: no `node`, no `typescript`, no
   `tsconfig`, a failed run or a timeout is a gap; rules that need symbols are UNKNOWN; import rules are unchanged;
   never PASS. A name whose module the compiler cannot resolve stays `unproven` (a gap `module_not_resolved`).
8. This step publishes symbols for the Explorer only. `Profile::import_level_only` does not change: the core still
   refuses each rule that needs symbol or call facts for TypeScript. A later decision can split "states symbols" from
   "states calls".
9. A cause that the provider cannot state is not a coverage gap row: a row would make the import scope incomplete and
   could change a verdict that does not depend on declarations. The cause is a part of the premise of the scan, and
   each symbol that is incomplete says so itself (`signature_complete` is false when a type is not written). The
   `unknowns` operation of the Shared Query returns the premise as `scope_premise`. A coverage gap is a window: the
   rule `WINDOWS-ACCEPTED` counts it, and a gap that states the effect `Symbols` also holds each rule that reads module
   code. Both would change a verdict that does not read declarations. The tests compare the verdict, the rule rows,
   the scope holds and the coverage of a plain scan with those of a scan with the switch on, for no toolchain, a type
   error and success: they must be equal.
10. Trust. With the switch on, the scan runs the `node` of the `PATH` and the `typescript` package of the project, and
    through it the project's own code of the toolchain. The operator takes that trust with the switch. The provider
    script is written for each run into a new directory that only this user can open (mode 0700, exclusive create,
    removed after the run). The runner never executes a file that it did not just write.
11. Limits of the parameter facts. The Facts `Parameter` has no field for an optional parameter (`x?: T`): the written
    type text does not show the question mark. A rest parameter has the kind `varargs`; a default is stored as written.
    A written type that the Facts `TypeShape` does not accept is counted in the premise (`typescript_shape_unread`).

**What this supersedes.**
- AD-2390: the clause "TypeScript: Import level only", for declarations behind the switch.
- AD-210 ("analysis needs no Node runtime and executes no project code"): the native reader stays Node-free; the
  provider needs Node and runs the project's `typescript` package, and only behind the switch.
- AD-226 ("restoring a Node collector" rejected; the compiler check is a development step): one opt-in provider of
  declaration facts.
- AD-261 ("ask `tsc` at scan time" rejected: Node, version-dependent): for declaration facts only. The compiler
  version and the `tsconfig` digest are evidence and change the snapshot.
AD-1130 applies; AD-3245 is answered in the Data owner's draft v3 (the compiler is the established implementation;
no own declaration reader is written).

**Measured (Studio `studio/src`, 66 files, TypeScript 5.9.3, Node 26).** The provider returns 277 exported symbols
(171 functions, 58 interfaces, 30 type aliases, 15 constants, 3 enums) in 0.45 s without a full type check, with 66
input digests, and 15 gaps (9 unresolved modules, 6 unwritten parameter types). `fetchMapPage`
(`studio/src/studio-api.ts:402`) has four written parameters and the return `Promise<MapResponse>`, where
`MapResponse` links `studio/src/studio-model.ts:120`. With the Studio project as it is (no `typescript` reachable from
`studio/`) the provider returns the gap `typescript_not_found` and no symbol.

**Not done in this step.** The inferred field and its Facts version (Facts 17 and 18); type links of interface
fields (an `AttributeDeclaration` has no shape; the field types are written text); gap rows at the place of a
parameter (the premise states the counts); the `typescript` devDependency of `studio/package.json` (the Studio
owner's change; pin `5.9.3` like `tools/browser-runtime`); calls.

**Check.** `tests/test_typescript_provider.py` (the provider), `tests/test_cli_typescript_declarations.py` (the
real core and the Shared Query) and `native/collect/src/typescript_declarations_tests.rs`.

**Amended after the Codex review of #2491.** A configuration that fails to load (a missing `extends`, no input file)
is a gap `tsconfig_error` with the compiler code, never silence. The digest of a measured input is the digest of the
file bytes (the compiler strips a byte-order mark from its text, so a digest of that text never matches the core's).
A re-export of an overload set is one alias record at its export specifier. The snapshot key takes the compiler from the
folder of the configured `tsconfig` with the rules of Node, as the provider does. The `unknowns` answer reads the premise
only when the snapshot holds a frame.

**Amended after the independent review of #2508.** (1) A configuration that fails to load publishes NO symbol: the compiler
ran on fallback settings, so its facts are not those of the project; each error is a gap `tsconfig_error`. (2) The digest of a
measured input is taken from the bytes that the compiler host read, in the same read (a file that changes after the read
cannot pair new bytes with an old text). (3) The public surface of an overloaded function is its overload signatures; the
implementation signature is not published. (4) An alias of an overload set names the first overload and a gap
`alias_overloads_not_carried` says that the others are not carried. (5) The compiler is a `node_modules/typescript` of the folder of the tsconfig or of a folder above it, the same folders
that the snapshot key reads. A compiler that only a global folder of Node holds (`NODE_PATH`, `~/.node_modules`) is refused
with the gap `typescript_not_found`, because the key could not see it change. (6) A tsconfig that cannot be read is the gap
`tsconfig_unreadable` and the provider reports no run. Limits: the tsconfig and the files that it `extends` are not
digested inputs of the snapshot (the digest of the tsconfig is evidence only); the default name `tsconfig.json` stands in
`native/collect/src/config.rs` and in `core_explorer_identity.py`.
The input read of the compiler host decodes as `ts.sys.readFile` does: a UTF-16 byte-order mark in either order, else UTF-8.
The digest is always that of the raw bytes.
