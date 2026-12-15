// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_snapshot::test_tree::Tree;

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
    assert!(scan.gaps.iter().any(|gap| {
        gap.at.as_ref().is_some_and(|at| at.line == 4) && gap.reason.contains("run.js")
    }));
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
fn detached_installed_js_uses_its_package_module_format() {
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
    let witness = scan
        .gaps
        .iter()
        .find(|gap| gap.reason.contains("through node_modules/inner/entry.js"))
        .unwrap();
    assert!(witness.reason.ends_with(": local.ts"));
    assert_eq!(
        witness.at.as_ref().map(|at| (at.file.as_str(), at.line)),
        Some(("app.mts", 1))
    );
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
fn installed_declarations_do_not_hide_runtime_imports_or_dynamic_loaders() {
    for (body, expected) in [
        ("export {x} from '../../hidden.mjs';", "hidden.mjs"),
        (
            "export const x = require('node:module').createRequire(__filename)('../../hidden.mjs');",
            "createRequire",
        ),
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
        assert!(scan.gaps.iter().any(|g| g.reason.contains("pkg/index.js")
            && g.reason.contains(expected)
            && g.at.as_ref().is_some_and(|at| at.file == "entry.mjs")));
    }
}

#[test]
fn two_installed_entries_keep_their_own_sites_and_one_blocker() {
    let scan = scan(&[
        ("tsconfig.json", NODE),
        ("entry.cjs", "require('pkg');\nrequire('pkg/other.cjs');"),
        ("node_modules/pkg/package.json", r#"{"main":"index.cjs"}"#),
        ("node_modules/pkg/index.cjs", "require('./witness.cjs');"),
        ("node_modules/pkg/other.cjs", "require('./witness.cjs');"),
        ("node_modules/pkg/witness.cjs", "void module[key];"),
    ]);
    assert_eq!(scan.gaps.len(), 2);
    let first = &scan.gaps[0];
    let second = &scan.gaps[1];
    assert_ne!(first.reason, second.reason);
    assert_ne!(
        first.at.as_ref().unwrap().line,
        second.at.as_ref().unwrap().line
    );
    assert_eq!(first.detail, second.detail);
    assert!(first.detail.as_ref().unwrap().contains("witness.cjs:1:6"));
}

#[test]
fn installed_commonjs_reports_the_first_loader_use_that_can_escape() {
    for (use_site, expected) in [
        ("void (module && module.exports);", None),
        (
            "void (module && module[key]);",
            Some("witness.cjs:2:17 (`module[key]`)"),
        ),
        (
            "const load = typeof require === 'function' && require;",
            Some("witness.cjs:2:47 (`require`)"),
        ),
    ] {
        let body = format!("void typeof (module); void typeof require;\n{use_site}");
        let scan = scan(&[
            ("tsconfig.json", NODE),
            ("entry.cjs", "require('pkg');"),
            ("node_modules/pkg/package.json", r#"{"main":"index.cjs"}"#),
            ("node_modules/pkg/index.cjs", "require('./witness.cjs');"),
            ("node_modules/pkg/witness.cjs", &body),
        ]);
        if let Some(expected) = expected {
            assert!(
                scan.gaps.iter().any(|gap| {
                    gap.reason.contains("through node_modules/pkg/witness.cjs:")
                        && gap.reason.contains(expected)
                        && gap.at.as_ref().is_some_and(|at| at.file == "entry.cjs")
                }),
                "{:?}",
                scan.gaps.iter().map(|gap| &gap.reason).collect::<Vec<_>>()
            );
        } else {
            assert!(scan.gaps.is_empty());
        }
    }
}

#[test]
fn detached_module_augmentations_use_the_compiler_resolver() {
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
fn a_package_with_only_declarations_has_no_runtime_dependency_to_follow() {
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
    assert!(scan.gaps.is_empty());
    assert!(
        matches!(&scan.files[0].imports[0].target, Target::External{package} if package=="pkg")
    );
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
