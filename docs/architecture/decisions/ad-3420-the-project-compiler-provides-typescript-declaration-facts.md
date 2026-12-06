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
4. The provider runs only when the operator allows it, like the Rust compiler facts (AD-1130): the setting of the
   scanned repository only asks; one process-environment switch, read in one place, allows it; the switch is not
   passed to the child; the child runs with a cleared environment, a timeout and an output limit. The name of the
   switch is the owner's decision.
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
8. A profile flag splits: TypeScript "states symbols" becomes true when the provider ran; "states calls" stays false.
   `unused_public` stays refused for TypeScript (it needs calls).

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
(`studio/src/studio-api.ts:381`) has four written parameters and the return `Promise<MapResponse>`, where
`MapResponse` links `studio/src/studio-model.ts:120`. With the Studio project as it is (no `typescript` reachable from
`studio/`) the provider returns the gap `typescript_not_found` and no symbol.

**Not done in this step.** The Rust runner (discovery, switch, limits), the FACTS records and the publication of the
symbols; the inferred field and its Facts version; the `typescript` devDependency of `studio/package.json` (the
Studio owner's change; pin `5.9.3` like `tools/browser-runtime`).

**Check.** `tests/test_typescript_provider.py`.
