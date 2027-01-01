// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

use archkeel_source::{test_tree::Tree, work};
use serde_json::{Value, json};
use tsrs_compiler::Context;

use super::*;

fn observe<T>(file: &str, code: &str, inspect: impl FnOnce(&Project<'_>, P<SourceFile>) -> T) -> T {
    let config =
        json!({"files":[file],"compilerOptions":{"allowJs":true,"noEmit":true}}).to_string();
    let tree = Tree::new(&[("tsconfig.json", &config), (file, code)]);
    let request = crate::compiler::Request::new(tree.path());
    work::bounded(|| {
        let context = Context::background();
        let (project, _) =
            crate::compiler::project::compile(&context, &request, &mut Vec::new()).unwrap();
        inspect(&project, project.files[0])
    })
    .unwrap()
}

fn project_runtime(code: &str) -> Value {
    observe("entry.ts", code, |project, source| {
        serde_json::to_value(collect(project, source).unwrap()).unwrap()
    })
}

#[test]
fn runtime_reassignment_preserves_global_write_and_opaque_effects() {
    let facts = project_runtime(
        "export {};\n\
         const fresh = {}; Object.assign(fresh, { x: 1 });\n\
         let stale = {}; ({ stale } = source); Object.assign(stale, { x: 1 });\n\
         function* run() { /*🧭*/ Reflect.set(input, 'x', 1); typeof window; }\n\
         globalThis['Fun'+'ction'](code);",
    );
    let effects = facts["effects"].as_array().unwrap();
    let got: Vec<_> = effects
        .iter()
        .map(|effect| (&effect["kind"], &effect["operation"]["expression"]))
        .collect();
    assert_eq!(
        json!(got),
        json!([
            ["dynamic", "{ stale } = source"],
            ["dynamic", "Object.assign(stale, { x: 1 })"],
            ["write", "Reflect.set(input, 'x', 1)"],
            ["unresolved", "globalThis"]
        ])
    );
    assert_eq!(
        effects[2]["operation"]["items"],
        json!([["generator_function_declaration", "run"]])
    );
    assert_eq!(effects[2]["operation"]["place"]["column"], 26);
    assert_eq!(effects[3]["exact"], false);
}

#[test]
fn runtime_http_and_loader_use_compiler_aliases() {
    let facts = project_runtime(
        "import { get as fetch } from 'node:https';\n\
         export function ready() { return fetch('https://service.test/ready'); }\n\
         export function opaque() { return fetch(url); }",
    );
    let requests = facts["http_gets"].as_array().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["caller"], "ready");
    assert_eq!(requests[0]["url"], "https://service.test/ready");
    assert_eq!(requests[0]["call"]["line"], 2);
    assert_eq!(requests[0]["import"]["line"], 1);
    assert_eq!(requests[1]["caller"], "opaque");
    assert!(requests[1]["url"].is_null());
    let shadowed = project_runtime(
        "import { get as fetch } from 'node:https';\n\
         export function shadowed(fetch: CallableFunction) { return fetch('https://service.test/ready'); }",
    );
    assert_eq!(shadowed["http_gets"], json!([]));
    let loader = project_runtime(
        "import { createRequire as build } from 'node:module';\n\
         import * as mod from 'module';\n\
         build(import.meta.url)('./hidden');\n\
         mod.createRequire(import.meta.url);\n\
         function local(build: CallableFunction) { build('safe'); }",
    );
    let effects = loader["effects"].as_array().unwrap();
    let observed: Vec<_> = effects
        .iter()
        .map(|effect| &effect["operation"]["expression"])
        .collect();
    assert_eq!(
        json!(observed),
        json!([
            "build(import.meta.url)",
            "mod.createRequire(import.meta.url)"
        ])
    );
}

#[test]
fn runtime_checks_wrapper_and_fragment_spans_before_admitting_page_effects() {
    let prefix = "(function () {\n";
    let first = "let shared = 0;";
    let second = "shared = 2; function load() { eval(input); }";
    let code = format!("{prefix}{first}\n{second}\n}})();");
    let start = u32::try_from(prefix.len()).unwrap();
    let end = start + u32::try_from(first.len()).unwrap();
    let last = end + 1 + u32::try_from(second.len()).unwrap();
    observe("entry.js", &code, |project, source| {
        let mut checker = project
            .program
            .get_type_checker_for_file_exclusive(project.context, source);
        let facts = collect_page(
            &mut checker,
            source,
            false,
            Some(&[start..end, (end + 1)..last]),
        )
        .unwrap();
        assert!(facts.valid);
        assert_eq!(facts.effects.len(), 1);
        let effect = &facts.effects[0];
        assert_eq!(
            serde_json::to_value(effect).unwrap()["operation"]["expression"],
            "eval(input)"
        );
        let refused = collect_page(
            &mut checker,
            source,
            false,
            Some(&[start..end, (end + 1)..last - 1]),
        )
        .unwrap();
        assert!(!refused.valid);
        assert!(refused.effects.is_empty());
    });
}

#[test]
fn runtime_classic_loops_stay_dynamic_and_implicit_commonjs_bindings_stay_global() {
    let facts = project_runtime("for (var top of source) {}");
    let effects = facts["effects"].as_array().unwrap();
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0]["kind"], "dynamic");
    assert_eq!(effects[0]["operation"]["expression"], "top");
    observe(
        "entry.js",
        "module.exports = { supported: true };",
        |project, source| {
            let facts = serde_json::to_value(collect(project, source).unwrap()).unwrap();
            let effects = facts["effects"].as_array().unwrap();
            assert_eq!(effects.len(), 1);
            assert_eq!(effects[0]["kind"], "write");
            assert_eq!(
                effects[0]["operation"]["expression"],
                "module.exports = { supported: true }"
            );
        },
    );
}

#[test]
fn runtime_write_through_fresh_object_uses_the_nested_receiver() {
    let facts = project_runtime(
        "export function mutate(shared: { hidden: number }) {
            const local = { ref: shared };
            local.ref = shared;
            local.ref.hidden = 7;
        }",
    );
    let effects = facts["effects"].as_array().unwrap();
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0]["kind"], "dynamic");
    assert_eq!(
        effects[0]["operation"]["expression"],
        "local.ref.hidden = 7"
    );
}

#[test]
fn runtime_indirect_eval_does_not_hide_or_taint_local_writes() {
    observe(
        "entry.mjs",
        "export function run(code) {
            const local = {};
            (0, eval)(code);
            local.value = 1;
        }",
        |project, source| {
            let facts = serde_json::to_value(collect(project, source).unwrap()).unwrap();
            let effects = facts["effects"].as_array().unwrap();
            assert_eq!(effects.len(), 1);
            assert_eq!(effects[0]["kind"], "dynamic");
            assert_eq!(effects[0]["operation"]["expression"], "(0, eval)(code)");
        },
    );
}

#[test]
fn runtime_respects_shadowed_eval() {
    observe(
        "entry.js",
        "function local(eval, code) {
            const local = {};
            eval(code);
            (0, eval)(code);
            local.value = 1;
        }",
        |project, source| {
            let facts = serde_json::to_value(collect(project, source).unwrap()).unwrap();
            let effects = facts["effects"].as_array().unwrap();
            assert_eq!(effects.len(), 1);
            assert_eq!(effects[0]["kind"], "write");
        },
    );
}

#[test]
fn global_reads_keep_plain_and_measured_members_apart_from_open_reads() {
    // (code, kind of the one read effect, exact)
    for (code, kind, exact) in [
        (
            "export const size = window.innerWidth;",
            "global_read",
            true,
        ),
        ("export const size = self.innerWidth;", "global_read", false),
        ("void window.innerWidth;", "global_read", false),
        ("export const host = window;", "unresolved", false),
        ("export const size = window[key];", "unresolved", false),
        (
            "export const size = window.require('pkg');",
            "unresolved",
            false,
        ),
        (
            "export const size = window.loader.value;",
            "unresolved",
            false,
        ),
        (
            "export const size = (window.name as any).length;",
            "unresolved",
            false,
        ),
        (
            "export function clear() { delete (window.name); }",
            "unresolved",
            false,
        ),
        (
            "export function size(window: Window) { return window.innerWidth; }",
            "global_read",
            false,
        ),
        (
            "export const size = window.innerWidth; const {window} = host;",
            "global_read",
            false,
        ),
        (
            "export const size = window.innerWidth; eval('1');",
            "global_read",
            false,
        ),
    ] {
        let facts = project_runtime(code);
        let reads: Vec<_> = facts["effects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|effect| matches!(effect["kind"].as_str(), Some("global_read" | "unresolved")))
            .collect();
        assert!(!reads.is_empty(), "{code}");
        assert!(
            reads
                .iter()
                .all(|effect| effect["kind"] == kind && effect["exact"] == exact),
            "{code}: {reads:?}"
        );
    }
}

#[test]
fn unproven_local_map_dom_ref_alias_and_setter_writes_stay_dynamic() {
    fn runtime_with_files(extra_files: &[(&str, &str)], code: &str) -> Value {
        let mut files = vec![
            (
                "tsconfig.json",
                r#"{"files":["entry.ts"],"compilerOptions":{"target":"ES2022","lib":["ES2022","DOM"],"strict":true,"noEmit":true}}"#,
            ),
            ("entry.ts", code),
        ];
        files.extend_from_slice(extra_files);
        let tree = Tree::new(&files);
        let request = crate::compiler::Request::new(tree.path());
        work::bounded(|| {
            let context = Context::background();
            let (project, _) =
                crate::compiler::project::compile(&context, &request, &mut Vec::new()).unwrap();
            let source = project
                .files
                .iter()
                .copied()
                .find(|f| f.file_name().ends_with("entry.ts"))
                .unwrap();
            serde_json::to_value(collect(&project, source).unwrap()).unwrap()
        })
        .unwrap()
    }

    for (name, extra, code, expected) in [
        (
            "local_and_nested_map_counters",
            &[][..],
            r#"
interface Folder { name: string; path: string; children: Map<string, Folder>; count: number; }
function folder(name: string, path: string): Folder {
  return { name, path, children: new Map(), count: 0 };
}
export function groupPaths(items: { key: string; name: string }[]) {
  const parts = new Map<string, Folder>();
  for (const item of items) {
    let group = parts.get(item.key);
    if (!group) {
      group = folder(item.key, "");
      parts.set(item.key, group);
    }
    group.count++;
    let next: Folder | undefined = group.children.get(item.name);
    if (!next) {
      next = folder(item.name, item.name);
      group.children.set(item.name, next);
    }
    next.count++;
  }
  return parts;
}
"#,
            vec!["group.count++", "next.count++"],
        ),
        (
            "non_reassigned_map_get",
            &[][..],
            r#"
interface Folder { count: number; }
export function nonReassigned() {
  const parts = new Map<string, Folder>();
  parts.set("a", { count: 0 });
  const group = parts.get("a");
  if (group) group.count++;
}
"#,
            vec!["group.count++"],
        ),
        (
            "react_ref_dom_write",
            &[(
                "react.d.ts",
                r#"
declare module "react" {
  export interface RefObject<T> { current: T; }
  export function useRef<T>(initialValue: T): RefObject<T>;
}
"#,
            )][..],
            r#"
/// <reference path="./react.d.ts" />
import { useRef } from "react";
export function Callers() {
  const section = useRef<HTMLDetailsElement | null>(null);
  function openList() {
    if (section.current) {
      section.current.open = true;
    }
  }
  return openList;
}
"#,
            vec!["section.current.open = true"],
        ),
        (
            "unknown_alias_and_escaped_map",
            &[][..],
            r#"
interface Folder { count: number; }
export function aliasWrite(shared: Folder) {
  const alias = shared;
  alias.count++;
}
export function escapedMapWrite(external: Folder[]) {
  const parts = new Map<string, Folder>();
  const group: Folder = { count: 0 };
  parts.set("a", group);
  external.push(group);
  const fetched = parts.get("a");
  if (fetched) fetched.count++;
}
"#,
            vec!["alias.count++", "fetched.count++"],
        ),
        (
            "class_setter",
            &[][..],
            r#"
declare function notify(v: number): void;
class Counter {
  private _count = 0;
  get count() { return this._count; }
  set count(v: number) { this._count = v; notify(v); }
}
export function classSetter() {
  const c = new Counter();
  c.count++;
}
"#,
            vec!["c.count++"],
        ),
    ] {
        let facts = runtime_with_files(extra, code);
        let got: Vec<_> = facts["effects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["kind"].as_str().unwrap(),
                    e["exact"].as_bool().unwrap(),
                    e["operation"]["expression"].as_str().unwrap(),
                )
            })
            .collect();
        let want: Vec<_> = expected
            .iter()
            .map(|expr| ("dynamic", true, *expr))
            .collect();
        assert_eq!(got, want, "{name}");
    }
}
