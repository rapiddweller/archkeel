# AD-488 A source file that the TSConfig drops is a coverage gap

**Status.** Proposed. Part of #880. It closes a false PASS of release 4.0.1 and of the core.

**Problem.** The TypeScript collector reads the files that the TSConfig selects (`files`,
`include`, `exclude`, `allowJs`, `extends`) inside the scan roots (`config.rs::load_config`).
A file under the scan roots that the TSConfig drops was never discovered. So the scope proof found a
complete scope, and an import in the dropped file could not fail a rule. Release 4.0.1 gives the
same PASS (exit 0).

**Decision.**
1. After the collection, the collector lists the project source under the scan roots without the
   TSConfig (`native/typescript/src/unselected.rs`): each file with a TypeScript, declaration or
   JavaScript suffix in any letter case, also in a dot directory and also a `.min.js`.
2. Each project source file that the collection did not read is one collection gap with its
   module: "Source file under the scan roots is not selected by the TSConfig: <path>". It is not a
   pair gap, so the coverage is incomplete and no rule of the run can PASS. A dropped file that a
   selected file imports is still read, so its imports can FAIL a rule.
3. A name or a directory is not a proof that a file is generated. A file beside its source (`a.js`,
   `a.jsx`, `a.d.ts`, `a.tsx` beside `a.ts`; `.mjs`/`.d.mts` beside `.mts`; `.cjs` beside `.cts`)
   and a file in the `outDir` or `declarationDir` are project source. A hand-written file can have
   each of these names, and `noEmit` writes nothing.
4. Model boundary, not a proof: the code of an installed package is outside the model. A package
   in `node_modules` or `jspm_packages` beside a `package.json`, or in `bower_components` beside a
   `bower.json`, is not listed under these conditions: the manifest is a file that holds a JSON
   object; the TSConfig selects no file in the package; no import of any form (alias, `baseUrl`,
   `rootDirs`, relative path) resolves into it other than by a `node_modules` search; and no
   `typeRoots` entry, `types` name or `/// <reference types>` directive reaches it. A package that
   breaks one condition is listed, not the whole directory. The open form: a bare import that a
   `node_modules` search resolves into a package whose code imports project source by a relative
   path. It gives PASS in the core and in 4.0.1, and `docs/known-limits.md` lists it as an open
   false-PASS class. [AD-4107](ad-4107-govern-structural-boundaries.md#amendment-what-a-pass-states) makes it a known limit, because the
   import is not in a scanned file. To list each package of each bare import would make every project UNKNOWN.
5. An unlisted package is skipped before the walk marks its real path as seen. So a link from an
   exempt name to project source does not hide the project source.
6. A test source that a request with `exclude_test_sources = true` removes is not a gap (AD-313).
7. `references` keeps its existing gap: "Project references require separately observed projects".

**Measurement.** `fixtures/matrix.json`: only `L-nest-realworld` changes, from 68 to 71 gaps (three
`*.spec.ts` under `src/` that its TSConfig excludes); its six rules were UNKNOWN before.
`H-typescript` stays 9 PASS and 1 UNKNOWN. Of the 147 TypeScript corpus cases, one case gets a gap:
`s4/a-test-file-without-the-exclusion-passes`, whose excluded test file imports the undeclared
package `left-pad`. The browser contract keeps its 881 gaps. The Studio UI contract gets one gap:
`src/archkeel/studio/ui/studio.js`, the checked-in bundle that its TSConfig does not select. The
bundle is code that no rule read, so `docs/architecture/target/studio-ui-expected.json` names
the gap (269 to 270 pinned gaps).

**Limits.** The gap holds every rule of the run, not only the rules that read the file. A built
`dist` or emitted files under a scan root are gaps: narrow the scan roots to the source. The type
packages that the compiler adds without a `types` list are outside the model, as a bare import is.
`typeRoots` in an extended TSConfig resolve from the configured TSConfig. The collector reads one
TSConfig. A gitignored source under the scan roots is project source.

**Amendment (#1528, #1607).** The same walk also lists the code forms that the profile has no
parser for: `.vue`, `.svelte`, `.astro`, `.mdx`, `.es6`, and an `.html`, `.htm` or `.svg` file that
can hold code (a script element, an `on*` handler, a `javascript:` URL, `srcdoc`, or a `data:` URL
of a page or an SVG; a lexical check that over-matches on purpose). Each is a gap that names the
file and the form. No parser is added: the gap is the sound answer.

**Rejected.** Exempt emitted names or build output directories: a name proves nothing. Decide by
the alias bases: a base above the package misses it; the resolved file decides. Read a
dropped file for its imports: it adds modules that the compiler does not see. Skip dot directories,
`.min.js` or upper-case suffixes: a silent limit. Keep 4.0.1 behaviour: a silent false PASS.

**Tests.** `tests/test_cli_core_ts_config_dropped.py` (eight forms, the findings of both reviews of
#1160, `references`, two controls, a dropped file that a selected file imports),
`native/typescript/src/unselected_tests.rs`, the `L-nest-realworld` golden reply and
`fixtures/matrix.json`.
