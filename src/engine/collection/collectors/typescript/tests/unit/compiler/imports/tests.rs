// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_source::test_tree::Tree;

use crate::compiler::imports::resolution::builtin_names;
use crate::compiler::inputs::{Mode, Request};
use crate::compiler::{Output, Scan, inspect, work};

use crate::imports::Resolution as Target;

fn scan(files: &[(&str, &str)]) -> Scan {
    let project = Tree::new(files);
    inspect_project(&project, false).scan
}

fn inspect_project(project: &Tree, bundler: bool) -> Output {
    let mut request = Request::new(project.path());
    request.mode = Mode::Verification;
    request.scope.bundler = bundler;
    work::bounded(|| inspect(request)).unwrap().unwrap()
}

#[test]
fn bundled_assets_need_the_exact_installed_export_and_file() {
    let project = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler"}}"#,
        ),
        (
            "app.ts",
            "import '@scope/ui/style.css';\nimport '@scope/ui/private.css';\nimport '@scope/ui/missing.css';\nimport '@scope/ui/script.css';",
        ),
        (
            "node_modules/@scope/ui/package.json",
            r#"{"name":"@scope/ui","exports":{"./style.css":"./style.css","./missing.css":"./missing.css","./script.css":"./run.js"}}"#,
        ),
        ("node_modules/@scope/ui/style.css", "body {}"),
        ("node_modules/@scope/ui/private.css", "body {}"),
        ("node_modules/@scope/ui/script.css", "body {}"),
        ("node_modules/@scope/ui/run.js", "require(variable)"),
    ]);
    let standard = inspect_project(&project, false);
    assert!(
        standard
            .scan
            .gaps
            .iter()
            .any(|gap| gap.reason.contains("@scope/ui/style.css"))
    );
    let Output { scan, inputs, .. } = inspect_project(&project, true);
    let imports = &scan
        .files
        .iter()
        .find(|file| file.path == "app.ts")
        .unwrap()
        .imports;
    assert_eq!(imports.len(), 4);
    let target = |name| {
        &imports
            .iter()
            .find(|row| row.specifier.as_deref() == Some(name))
            .unwrap()
            .target
    };
    assert!(
        matches!(target("@scope/ui/style.css"), Target::External { package } if package == "@scope/ui")
    );
    for path in [
        "node_modules/@scope/ui/style.css",
        "node_modules/@scope/ui/package.json",
    ] {
        assert!(inputs.iter().any(|input| input.path == path), "{path}");
    }
    for specifier in ["@scope/ui/private.css", "@scope/ui/missing.css"] {
        assert!(matches!(target(specifier), Target::Unresolved { .. }));
    }
    assert!(
        matches!(target("@scope/ui/script.css"), Target::External { package } if package == "@scope/ui")
    );
    assert!(
        !scan
            .gaps
            .iter()
            .any(|gap| gap.at.as_ref().is_some_and(|at| at.line == 4))
    );
}

#[test]
fn an_installed_asset_cannot_prove_a_self_reference_or_browser_redirect() {
    for (owner, extra) in [
        (
            r#"{"name":"ui","exports":{"./style.css":{"browser":"./run.js"}}}"#,
            "",
        ),
        (r#"{"browser":{"ui/style.css":"./run.js"}}"#, ""),
        ("{}", r#","browser":{"./style.css":"./run.js"}"#),
    ] {
        let manifest =
            format!(r#"{{"name":"ui","exports":{{"./style.css":"./style.css"}}{extra}}}"#);
        let project = Tree::new(&[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler"}}"#,
            ),
            ("app.ts", "import 'ui/style.css';"),
            ("package.json", owner),
            ("run.js", "require(variable)"),
            ("node_modules/ui/package.json", &manifest),
            ("node_modules/ui/run.js", "require(variable)"),
            ("node_modules/ui/style.css", "body {}"),
        ]);
        let Output { scan, .. } = inspect_project(&project, true);
        assert!(
            scan.gaps.iter().any(|gap| gap
                .at
                .as_ref()
                .is_some_and(|at| at.file == "app.ts" && at.line == 1)),
            "{owner} {extra}"
        );
    }
}

#[test]
fn a_nested_package_condition_does_not_create_a_project_edge() {
    let scan = scan(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"allowJs":true,"module":"nodenext","noEmit":true},"include":["*.mts","*.ts"]}"#,
        ),
        ("app.mts", "import 'outer';"),
        ("local.ts", "export {};"),
        (
            "node_modules/outer/package.json",
            r#"{"name":"outer","version":"1.0.0","type":"module","exports":"./index.js"}"#,
        ),
        ("node_modules/outer/index.js", "import 'inner';"),
        (
            "node_modules/inner/package.json",
            r#"{"name":"inner","version":"1.0.0","type":"module","exports":{"import":"./entry.js","require":"./entry.cjs"}}"#,
        ),
        ("node_modules/inner/entry.js", "import '../../local.js';"),
        ("node_modules/inner/entry.cjs", "module.exports = {};"),
    ]);
    assert!(scan.gaps.is_empty());
    let app = scan.files.iter().find(|f| f.path == "app.mts").unwrap();
    assert!(matches!(app.imports[0].target, Target::External { .. }));
}

#[test]
fn a_module_tag_in_installed_jsdoc_is_not_a_loader_escape() {
    let scan = scan(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"allowJs":true,"module":"nodenext","noEmit":true}}"#,
        ),
        ("app.ts", "import 'pkg';"),
        (
            "node_modules/pkg/package.json",
            r#"{"name":"pkg","version":"1.0.0","type":"module","exports":"./index.js"}"#,
        ),
        (
            "node_modules/pkg/index.js",
            "/**\n * @module pkg\n */\nexport const x = 1;",
        ),
    ]);
    assert!(
        scan.gaps
            .iter()
            .all(|gap| !gap.reason.contains("CommonJS loader"))
    );
}

#[test]
fn jsdoc_keeps_the_owning_type_and_explicit_import_once() {
    let scan = scan(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"allowJs":true,"noEmit":true}}"#,
        ),
        (
            "app.js",
            "/** @type {import('./old').T} */\n/** @type {import('./current').T} */ let x;\n/** @import {X} from './named' */ let y;",
        ),
        ("old.ts", "export type T = number;"),
        ("current.ts", "export type T = number;"),
        ("named.ts", "export type X = number;"),
    ]);
    let imports = &scan
        .files
        .iter()
        .find(|file| file.path == "app.js")
        .unwrap()
        .imports;
    assert_eq!(
        imports
            .iter()
            .filter_map(|row| row.specifier.as_deref())
            .collect::<Vec<_>>(),
        ["./current", "./named"]
    );
    assert!(
        imports
            .iter()
            .all(|row| row.type_only && matches!(row.target, Target::Local { .. }))
    );
}

#[test]
fn an_unresolved_alias_and_an_ambiguous_star_keep_incomplete_routes() {
    let scan = scan(&[
        ("tsconfig.json", "{}"),
        ("app.ts", "import { x, broken }\nfrom './barrel';"),
        (
            "barrel.ts",
            "export * from './a'; export * from './b'; export { absent as broken } from './a';",
        ),
        ("a.ts", "export const x = 1;"),
        ("b.ts", "export const x = 2;"),
    ]);
    let imports = &scan
        .files
        .iter()
        .find(|file| file.path == "app.ts")
        .unwrap()
        .imports;
    assert_eq!(imports.len(), 2);
    for row in imports {
        assert_eq!(row.route_complete, Some(false));
        assert_eq!(row.site.excerpt, "import { x, broken }");
    }
    assert!(
        scan.gaps
            .iter()
            .any(|gap| gap.reason == "Unresolved export: ./a:absent")
    );
}

const NODE: &str = r#"{"compilerOptions":{"module":"NodeNext","target":"ES2022","allowJs":true}}"#;

#[test]
fn wrapped_and_escaped_commonjs_loaders_remain_visible() {
    let scan = scan(&[
        ("tsconfig.json", NODE),
        (
            "entry.cjs",
            "(require)('./hidden.cjs'); module.require('./hidden.cjs'); const load = require; load(name);",
        ),
        ("hidden.cjs", "void 0;"),
    ]);
    let imports = &scan
        .files
        .iter()
        .find(|f| f.path == "entry.cjs")
        .unwrap()
        .imports;
    assert_eq!(imports.len(), 2);
    assert!(imports.iter().all(
        |i| matches!(&i.target, Target::Local{runtime_file: Some(path),..} if path == "hidden.cjs")
    ));
    assert!(
        scan.gaps
            .iter()
            .any(|g| g.reason.contains("loader can escape")
                && g.at.as_ref().is_some_and(|at| at.file == "entry.cjs"))
    );
}

#[test]
fn compiler_substitution_does_not_prove_a_different_runtime_file() {
    let scan = scan(&[
        ("tsconfig.json", NODE),
        (
            "entry.mjs",
            "import {f} from './impl.mjs'; export function call(){return f()}",
        ),
        ("impl.mts", "export function f(){return 1}"),
        ("impl.mjs", "export function f(){return 2}"),
    ]);
    let entry = scan.files.iter().find(|f| f.path == "entry.mjs").unwrap();
    assert!(
        matches!(&entry.imports[0].target, Target::Local{file, runtime_file: None,..} if file=="impl.mts")
    );
    assert!(scan.gaps.iter().any(|g| {
        g.reason
            .contains("differs from compiler target: ./impl.mjs")
    }));
}

#[test]
fn installed_declarations_stop_at_the_direct_runtime_target() {
    for body in [
        "export {x} from '../../hidden.mjs';",
        "export const x = require('node:module').createRequire(__filename)('../../hidden.mjs');",
    ] {
        let scan = scan(&[
            ("tsconfig.json", NODE),
            ("entry.mjs", "import {x} from 'pkg'; console.log(x);"),
            ("hidden.mjs", "export const x = 1;"),
            (
                "node_modules/pkg/package.json",
                r#"{"name":"pkg","version":"1.0.0","type":"module","types":"./index.d.ts","main":"./index.js"}"#,
            ),
            (
                "node_modules/pkg/index.d.ts",
                "export declare const x: number;",
            ),
            ("node_modules/pkg/index.js", body),
        ]);
        let entry = scan.files.iter().find(|f| f.path == "entry.mjs").unwrap();
        assert!(matches!(&entry.imports[0].target, Target::External {package} if package == "pkg"));
        assert!(scan.gaps.is_empty());
    }
}

#[test]
fn two_importers_keep_their_sites_without_package_internals() {
    let scan = scan(&[
        ("tsconfig.json", NODE),
        ("entry.cjs", "require('pkg');\nrequire('pkg/other.cjs');"),
        ("node_modules/pkg/package.json", r#"{"main":"index.cjs"}"#),
        ("node_modules/pkg/index.cjs", "require('./witness.cjs');"),
        ("node_modules/pkg/other.cjs", "require('./witness.cjs');"),
        ("node_modules/pkg/witness.cjs", "void module[key];"),
    ]);
    assert!(scan.gaps.is_empty());
    let rows = &scan.files[0].imports;
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].site.line, rows[1].site.line), (1, 2));
    assert!(
        rows.iter()
            .all(|row| matches!(&row.target, Target::External { package } if package == "pkg"))
    );
}

#[test]
fn nested_module_augmentations_are_outside_the_project() {
    let scan = scan(&[
        ("tsconfig.json", NODE),
        ("entry.mjs", "import 'outer';"),
        (
            "node_modules/outer/package.json",
            r#"{"name":"outer","type":"module","types":"./index.d.ts","main":"./index.js"}"#,
        ),
        ("node_modules/outer/index.d.ts", "export {};"),
        ("node_modules/outer/index.js", "import 'inner';"),
        (
            "node_modules/inner/package.json",
            r#"{"name":"inner","type":"module","types":"./index.d.ts","main":"./index.js"}"#,
        ),
        (
            "node_modules/inner/index.d.ts",
            r#"import "outer"; declare module "outer" { interface Extra {} }"#,
        ),
        ("node_modules/inner/index.js", "export {};"),
    ]);
    assert!(
        scan.gaps.is_empty(),
        "{:?}",
        scan.gaps.iter().map(|g| &g.reason).collect::<Vec<_>>()
    );
}

#[test]
fn a_declaration_cannot_prove_a_value_import() {
    let scan = scan(&[
        ("tsconfig.json", NODE),
        ("entry.mjs", "import {x} from 'pkg'; console.log(x);"),
        (
            "node_modules/pkg/package.json",
            r#"{"name":"pkg","types":"./index.d.ts"}"#,
        ),
        (
            "node_modules/pkg/index.d.ts",
            "/// <reference path=\"global.d.ts\" />\nexport declare const x: number;",
        ),
        (
            "node_modules/pkg/global.d.ts",
            "declare var fromLocal: number;",
        ),
    ]);
    assert!(
        scan.gaps
            .iter()
            .any(|gap| gap.reason == "Unresolved module: pkg")
    );
    assert!(matches!(
        &scan.files[0].imports[0].target,
        Target::Unresolved { .. }
    ));
}

#[test]
fn value_and_type_imports_keep_their_own_package_identity() {
    let scan = scan(&[
        ("tsconfig.json", NODE),
        (
            "entry.ts",
            "import { x } from 'pkg'; import type { T } from 'pkg'; export const y: T = x;",
        ),
        (
            "node_modules/@types/pkg/package.json",
            r#"{"name":"@types/pkg","types":"index.d.ts"}"#,
        ),
        (
            "node_modules/@types/pkg/index.d.ts",
            "export type T = number; export declare const x: T;",
        ),
        (
            "node_modules/pkg/package.json",
            r#"{"name":"pkg","main":"index.js"}"#,
        ),
        ("node_modules/pkg/index.js", "exports.x = 1;"),
    ]);
    let rows = &scan
        .files
        .iter()
        .find(|f| f.path == "entry.ts")
        .unwrap()
        .imports;
    assert!(matches!(&rows[0].target, Target::External { package } if package == "pkg"));
    assert!(matches!(&rows[1].target, Target::External { package } if package == "@types/pkg"));
}

#[test]
fn a_package_export_pattern_resolves_one_plain_capture_for_each_condition() {
    let scan = scan(&[
        ("tsconfig.json", NODE),
        (
            "entry.mjs",
            "import 'pkg/languages/dart';\nimport 'pkg/languages/exact';\nimport 'pkg/languages/missing';",
        ),
        (
            "node_modules/pkg/package.json",
            r#"{"name":"pkg","exports":{
                "./languages/*":{"import":"./es/*.js","require":"./lib/*.js"},
                "./languages/exact":"./special.js"
            }}"#,
        ),
        ("node_modules/pkg/es/dart.js", ""),
        ("node_modules/pkg/special.js", ""),
    ]);
    let imports = &scan.files[0].imports;
    assert!(matches!(&imports[0].target, Target::External { package } if package == "pkg"));
    assert!(matches!(&imports[1].target, Target::External { package } if package == "pkg"));
    assert!(matches!(&imports[2].target, Target::Unresolved { .. }));
}

#[test]
fn a_builtin_has_one_canonical_name_and_states_each_written_name() {
    for (written, names) in [
        ("events", vec!["events", "node:events"]),
        ("node:events", vec!["events", "node:events"]),
        ("fs/promises", vec!["fs/promises", "node:fs/promises"]),
        ("node:fs/promises", vec!["fs/promises", "node:fs/promises"]),
        // Only the form with the prefix exists: `test` is another module.
        ("node:test", vec!["node:test"]),
        ("node:sqlite", vec!["node:sqlite"]),
        ("test", vec![]),
        ("sqlite", vec![]),
        ("node:unknown", vec![]),
        ("eventsource", vec![]),
    ] {
        assert_eq!(builtin_names(written), names, "{written}");
    }
}

#[test]
fn an_installed_package_takes_only_the_bare_name_of_a_builtin() {
    let scan = scan(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"nodenext","moduleResolution":"nodenext"}}"#,
        ),
        (
            "app.ts",
            "import 'events';\nimport 'node:events';\nimport 'node:fs';\nimport 'fs';",
        ),
        (
            "node_modules/events/package.json",
            r#"{"name":"events","main":"./events.js","types":"./events.d.ts"}"#,
        ),
        ("node_modules/events/events.js", "exports.once = 1;"),
        (
            "node_modules/events/events.d.ts",
            "export declare const once: number;",
        ),
    ]);
    let app = scan
        .files
        .iter()
        .find(|file| file.path == "app.ts")
        .unwrap();
    let target = |name| {
        let row = |row: &&crate::imports::Import| row.specifier.as_deref() == Some(name);
        &app.imports.iter().find(row).unwrap().target
    };
    assert!(matches!(target("events"), Target::External { package } if package == "events"));
    for (written, canonical) in [("node:events", "events"), ("node:fs", "fs"), ("fs", "fs")] {
        assert!(
            matches!(target(written), Target::Builtin { name } if name == canonical),
            "{written}"
        );
    }
}

/// The call loads the built-in module and never the installed package `events` (#3088).
#[test]
fn a_proven_builtin_load_is_an_import_also_without_the_types_of_node() {
    for receiver in ["process", "(process as any)", "process!"] {
        let scan = scan(&[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"module":"nodenext","moduleResolution":"nodenext","types":[]}}"#,
            ),
            (
                "app.ts",
                &format!(
                    "export const e = {receiver}.getBuiltinModule('node:events');\nfoo.getBuiltinModule('fs');\nexport function f(process: any) {{ process.getBuiltinModule('fs'); }}"
                ),
            ),
            (
                "node_modules/events/package.json",
                r#"{"name":"events","main":"./events.js"}"#,
            ),
            ("node_modules/events/events.js", "exports.once = 1;"),
        ]);
        let imports = &scan.files[0].imports;
        assert_eq!(imports.len(), 1, "{receiver}");
        assert!(matches!(&imports[0].target, Target::Builtin { name } if name == "events"));
        assert_eq!(imports[0].builtin_names, ["events", "node:events"]);
        assert_eq!(imports[0].specifier.as_deref(), Some("node:events"));
    }
}

/// One rule for each other object and for the function itself: a gap, and no import (#3088).
#[test]
fn a_builtin_load_on_an_unproven_object_is_a_gap() {
    for (code, gaps) in [
        (
            "import process from 'node:process'; process.getBuiltinModule('events');",
            1,
        ),
        (
            "import * as process from 'node:process'; process.getBuiltinModule('events');",
            1,
        ),
        (
            "import { getBuiltinModule } from 'node:process'; getBuiltinModule('events');",
            1,
        ),
        (
            "export function f(process: any) { process.getBuiltinModule('events'); }",
            1,
        ),
        (
            "declare const foo: any; foo.getBuiltinModule('x'); foo.other('events');",
            0,
        ),
        ("process.getBuiltinModule('events');", 0),
    ] {
        let scan = scan(&[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"module":"nodenext","moduleResolution":"nodenext","types":[]}}"#,
            ),
            ("app.ts", &format!("{code}\nexport {{}};")),
        ]);
        let found =
            (scan.gaps.iter()).filter(|gap| gap.reason == "Unproven call of getBuiltinModule");
        assert_eq!(found.count(), gaps, "{code}");
        let loads = (scan.files[0].imports.iter()).filter(
            |import| matches!(&import.target, Target::Builtin { name } if name == "events"),
        );
        assert_eq!(
            loads.count(),
            usize::from(code.starts_with("process.")),
            "{code}"
        );
    }
}
