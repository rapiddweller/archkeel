// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts file of one unit: the `build` line, the string table and the records (AD-1047).
//!
//! The file is JSON lines. Every id is an index in the string table of the same file.
//! Schema 1:
//!
//! - `build`: `schema`, `crate`, `unit`, `test`, `crate_types`, `rustc` (the text of `rustc -vV`),
//!   `driver_sha256`, `target_triple`, `cfg`, `cfg_args`, `cargo_lock_sha256`, and `files`:
//!   `[[path, sha256]]` for each source file that rustc read, with the hash that rustc made.
//!   `artifact_sources` holds the root and `[[name, file]]` of its direct modules after expansion.
//! - `str`: `v`, the string table. `end`: `lines`, the number of lines before it; always the last line.
//! - `mod`: `m`, `file`, `mentions`, `dyn`, `opaque`, `dyn_in`: the type reach of one module.
//!   A binary definition ID starts with its Cargo target file and a NUL. `binary_body` marks the
//!   reach of a binary body in a non-test unit (AD-1790).
//! - `binary_module`: `m`, `file`: the source file of a binary module, even without a MIR body.
//! - `fn`: `f`, `m`, `implements`: a generic function, with the bodies of its closures.
//! - `seed`: `to`, `args`; `edge`: `from`, `to`, `args`: type arguments of calls to a generic callee.
//! - `coerce`: `tr`, `src`, `src_dyn`, `param_in`: the source types of unsize casts to the `dyn` trait `tr`.
//!   `src_dyn` holds the `dyn` traits of the source (trait upcasting).
//! - `opaque`: `d`, `hidden`, `dyn`, `opaque` (opaque types and coroutines that the hidden type mentions). `adt`: `d`, `m`, `file`, `fields`, `dyn`.
//! - `sel`: `from`, `to`, `impl`, `file`, `impl_file`, `line`, `col`: a call of `PartialEq::eq` in module `from` that the
//!   compiler resolved to the `eq` of the impl `impl` in module `to`, a workspace impl (AD-1136). `impl_file` is the file
//!   that holds the `eq`. `line` and `col` are plain numbers.
//! - `call`: `from`, `to`, `callee`, `file`, `callee_file`, `touch`, `open`, `line`, `col`: a method call `x.m()` in module `from` that the
//!   compiler resolved to `callee`. `to` and `callee_file` are `null` when the callee is not workspace code. `touch` lists the
//!   files that the type arguments of the call can run, and `open` names the first type that made an argument not fully known (`null` when none did).
//!   `line` and `col` are plain numbers: the place of `m(..)` (AD-1185).
//!   In a `sel` or `call`, `operand` holds the nominal module, name and file, then the written type path (AD-2080).
//! - `fmt_arg`, `fmt_field`, `fmt_origin`: formatter argument, derived field, and Debug body evidence
//!   (AD-1970). `unit` is the original Cargo unit even after test merge. `owner`, `file`, `line`,
//!   `col` and `slot` identify the site. A Debug module names its contributor with `fmt_unit`.
//!   A null `stop` proves the formatter of `ty`; `hop` names the first type that stopped proof.
//!   `receivers` lists the types of the selected formatters.
//! - `test_registry`, `test_registration`: the bound registry and written tests excluded by AD-2010.
//!   `unit` names the original Cargo unit after merge; the configuration comes from the build line.
//! - `impl`: `trait`, `self`, `self_adts`, `assoc` (ADTs and opaque types), `assoc_dyn`, `items`, `m`, `file`, `line`, `run`, `expansion`.

use crate::state::State;
use crate::{items, json};
use rustc_middle::ty::TyCtxt;
use std::collections::BTreeMap;
use std::io::Write;

/// The schema number. The reader refuses any other number.
const SCHEMA: u32 = 1;
const TEST_SCOPE_SCHEMA: u32 = 2;

/// What the driver knows about its unit before it compiles.
pub(crate) struct Unit {
    pub(crate) indirect_calls: bool,
    pub(crate) root: String,
    target_source: Option<String>,
    file: String,
    stem: String,
    pub(crate) krate: String,
    pub(crate) test: bool,
    pub(crate) exclude_test_registrations: bool,
    crate_types: Vec<String>,
    cfg_args: Vec<String>,
    rustc_vv: String,
    target_triple: String,
    driver_sha256: String,
    lock_sha256: String,
    cfg: String,
    /// The directory of the members' manifests with the root source files of their targets (`AK_FACTS_MEMBERS`).
    members: BTreeMap<String, BTreeMap<String, TargetRole>>,
    /// The directory where each verified member run registers its crate id (`AK_FACTS_REGISTRY`).
    pub(crate) registry: String,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn after(args: &[String], flag: &str) -> Vec<String> {
    let mut found = Vec::new();
    for w in args.windows(2) {
        if w[0] == flag {
            found.push(w[1].clone());
        }
    }
    found
}

/// The root with `/` separators and a closing slash, after symbolic links (macOS `/var` is `/private/var`).
fn canonical_root(root: &str) -> String {
    let real = std::fs::canonicalize(root)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| root.to_string());
    format!("{}/", real.replace('\\', "/").trim_end_matches('/'))
}

enum TargetRole {
    Binary,
    Other,
}

fn member_targets(text: &str) -> BTreeMap<String, BTreeMap<String, TargetRole>> {
    let mut found: BTreeMap<String, BTreeMap<String, TargetRole>> = BTreeMap::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let (dir, file, role) = match fields.as_slice() {
            [dir, file, "bin"] => (dir, file, TargetRole::Binary),
            [dir, file, "other"] => (dir, file, TargetRole::Other),
            _ => continue,
        };
        found
            .entry((*dir).to_owned())
            .or_default()
            .insert((*file).to_owned(), role);
    }
    found
}

impl Unit {
    /// This run is a verified member: its `CARGO_MANIFEST_DIR` is the manifest directory of a workspace member,
    /// and its root source file is a root file of that same member. Nothing else makes a crate workspace code.
    pub(crate) fn bind_member(&mut self, root_file: &str, st: &mut State) -> Option<()> {
        let real = |text: &str| {
            std::fs::canonicalize(text)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .ok()
        };
        let dir = env("CARGO_MANIFEST_DIR").and_then(|d| real(&d))?;
        let file = real(&items::absolute(root_file))?;
        let role = self.members.get(&dir)?.get(&file)?;
        self.target_source = file.strip_prefix(&self.root).map(str::to_owned);
        if matches!(role, TargetRole::Binary) {
            st.names.binary_root = Some(self.target_source.clone()?);
        }
        Some(())
    }
}

/// The sysroot that `rustc` reports.
pub(crate) fn sysroot(rustc: &str) -> String {
    let out = std::process::Command::new(rustc)
        .args(["--print", "sysroot"])
        .output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

impl Unit {
    pub(crate) fn new(rustc: &str, args: &[String]) -> Option<Unit> {
        let dir = env("AK_FACTS_DIR")?;
        let krate = after(args, "--crate-name")
            .pop()
            .unwrap_or_else(|| "x".to_string());
        // The collector names a unit by the suffix of its `.rmeta` file, which is `extra-filename`.
        // `metadata` can differ from it, so it is only the fallback.
        let extra = args.iter().find_map(|a| a.strip_prefix("extra-filename=-"));
        let meta = extra
            .or_else(|| args.iter().find_map(|a| a.strip_prefix("metadata=")))
            .unwrap_or("")
            .to_string();
        let test = args.iter().any(|a| a == "--test");
        let stem = format!("{krate}-{meta}{}", if test { "-test" } else { "" });
        let vv = std::process::Command::new(rustc).arg("-vV").output().ok()?;
        let rustc_vv = String::from_utf8_lossy(&vv.stdout).to_string();
        let host = rustc_vv
            .lines()
            .find_map(|l| l.strip_prefix("host: "))
            .unwrap_or("")
            .to_string();
        Some(Unit {
            indirect_calls: env("AK_FACTS_INDIRECT_CALLS").as_deref() == Some("1")
                && !test
                && args.iter().any(|arg| {
                    arg.starts_with("--emit=")
                        && arg
                            .split(',')
                            .any(|part| part == "link" || part == "--emit=link")
                }),
            root: canonical_root(&env("AK_FACTS_ROOT")?),
            target_source: None,
            file: format!("{dir}/{stem}.jsonl"),
            stem,
            krate,
            test,
            exclude_test_registrations: env("AK_FACTS_EXCLUDE_TEST_REGISTRATIONS").as_deref()
                == Some("1"),
            crate_types: after(args, "--crate-type"),
            cfg_args: after(args, "--cfg"),
            rustc_vv,
            target_triple: after(args, "--target").pop().unwrap_or(host),
            driver_sha256: env("AK_FACTS_DRIVER_SHA256")?,
            lock_sha256: env("AK_FACTS_LOCK_SHA256")?,
            cfg: env("AK_FACTS_CFG")?,
            members: member_targets(&std::fs::read_to_string(env("AK_FACTS_MEMBERS")?).ok()?),
            registry: env("AK_FACTS_REGISTRY")?,
        })
    }
}

fn build_line(u: &Unit, files: &[(String, String)], artifact_sources: &str) -> String {
    let pairs: Vec<String> = files
        .iter()
        .map(|(p, h)| format!("[{},{}]", json::text(p), json::text(h)))
        .collect();
    let mut cfg_args = u.cfg_args.clone();
    cfg_args.sort();
    let schema = if u.exclude_test_registrations {
        TEST_SCOPE_SCHEMA
    } else {
        SCHEMA
    };
    format!(
        "{{\"k\":\"build\",\"schema\":{schema},\"crate\":{},\"unit\":{},\"test\":{},\"exclude_test_registrations\":{},\"crate_types\":{},\"rustc\":{},\"driver_sha256\":{},\"target_triple\":{},\"cfg\":{},\"cfg_args\":{},\"cargo_lock_sha256\":{},\"files\":[{}],\"artifact_sources\":{artifact_sources}}}",
        json::text(&u.krate),
        json::text(&u.stem),
        u.test,
        u.exclude_test_registrations,
        json::texts(&u.crate_types),
        json::text(&u.rustc_vv),
        json::text(&u.driver_sha256),
        json::text(&u.target_triple),
        json::text(&u.cfg),
        json::texts(&cfg_args),
        json::text(&u.lock_sha256),
        pairs.join(",")
    )
}

/// The hash that rustc made of each real source file of this crate, in the source map.
fn source_files(tcx: TyCtxt<'_>, root: &str) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = tcx
        .sess
        .source_map()
        .files()
        .iter()
        .filter(|f| !f.is_imported() && matches!(f.name, rustc_span::FileName::Real(_)))
        .map(|f| {
            let hash = f.src_hash.to_string();
            let sha = hash
                .strip_prefix("sha256=")
                .map(str::to_string)
                .unwrap_or(hash);
            (
                items::relative(root, &f.name.prefer_local_unconditionally().to_string()),
                sha,
            )
        })
        .collect();
    files.sort();
    files
}

fn artifact_sources(tcx: TyCtxt<'_>, root: &str, target: &str) -> String {
    let source_map = tcx.sess.source_map();
    let mut children: Vec<String> = tcx
        .hir_root_module()
        .item_ids
        .iter()
        .filter_map(|&id| {
            let rustc_hir::ItemKind::Mod(name, body) = tcx.hir_item(id).kind else {
                return None;
            };
            let file = source_map.span_to_filename(body.spans.inner_span);
            let path = items::relative(root, &file.prefer_local_unconditionally().to_string());
            Some(format!(
                "[{},{}]",
                json::text(name.as_str()),
                json::text(&path)
            ))
        })
        .collect();
    children.sort();
    format!("[{},[{}]]", json::text(target), children.join(","))
}

/// Write the facts of the whole crate. A failure to write stops the build: no file means no facts.
pub(crate) fn write(u: &Unit, tcx: TyCtxt<'_>, st: &mut State) {
    let mut lines: Vec<String> = Vec::new();
    items::opaques(tcx, st, &mut lines);
    items::items(tcx, st, &mut lines);
    items::foreign(tcx, st, &mut lines);
    items::open(tcx, st, &mut lines);
    items::supers(tcx, st, &mut lines);
    items::close_erased(st);
    let ptr = st.names.text("<ptr>");
    for (key, flow) in &st.via {
        if *key == ptr || st.erased_adts.contains(key) {
            lines.push(format!(
                "{{\"k\":\"via\",\"e\":{key},\"adts\":{},\"dyn\":{}}}",
                json::ids(&flow.adts),
                json::ids(&flow.dyns)
            ));
        }
    }
    for (m, file) in &st.binary_modules {
        lines.push(format!(
            "{{\"k\":\"binary_module\",\"m\":{m},\"file\":{file}}}"
        ));
    }
    let unit = st.names.text(&u.stem);
    if let Some(registry) = crate::TEST_REGISTRY.get() {
        let main = st.names.def(tcx, registry.main.to_def_id());
        lines.push(format!(
            "{{\"k\":\"test_registry\",\"unit\":{unit},\"main\":{main}}}"
        ));
        for entry in &registry.tests {
            let file = items::span_file(tcx, st, entry.attribute);
            let line = tcx
                .sess
                .source_map()
                .lookup_char_pos(entry.attribute.lo())
                .line;
            let descriptor = st.names.def(tcx, entry.descriptor.to_def_id());
            let wrapper = st.names.def(tcx, entry.wrapper.to_def_id());
            let test = st.names.def(tcx, entry.test.to_def_id());
            lines.push(format!(
                "{{\"k\":\"test_registration\",\"unit\":{unit},\"descriptor\":{descriptor},\"wrapper\":{wrapper},\"item\":{test},\"file\":{file},\"line\":{line}}}"
            ));
        }
    }
    let debug = tcx
        .get_diagnostic_item(rustc_span::sym::Debug)
        .map(|id| st.names.def(tcx, id));
    for (m, f) in &st.modules {
        let binary_body = st.names.binary_root.is_some() && !u.test;
        let formatting = if debug.is_some_and(|id| f.dyns.contains(&id) || f.dyn_in.contains(&id)) {
            format!(",\"fmt_unit\":{unit}")
        } else {
            String::new()
        };
        lines.push(format!(
            "{{\"k\":\"mod\",\"m\":{m},\"file\":{},\"mentions\":{},\"dyn\":{},\"opaque\":{},\"dyn_in\":{},\"erased\":{},\"binary_body\":{binary_body}{formatting}}}",
            f.file, json::ids(&f.mentions), json::ids(&f.dyns), json::ids(&f.opaques), json::ids(&f.dyn_in), f.erased
        ));
    }
    for (id, f) in &st.fns {
        let implements = f.implements.map_or("null".to_string(), |n| n.to_string());
        lines.push(format!(
            "{{\"k\":\"fn\",\"f\":{id},\"m\":{},\"implements\":{implements}}}",
            f.module
        ));
    }
    for (to, a) in &st.seeds {
        lines.push(format!(
            "{{\"k\":\"seed\",\"to\":{to},\"args\":{},\"dyn\":{}}}",
            json::ids(&a.adts),
            json::ids(&a.dyns)
        ));
    }
    for ((from, to), a) in &st.edges {
        lines.push(format!(
            "{{\"k\":\"edge\",\"from\":{from},\"to\":{to},\"args\":{},\"dyn\":{},\"param\":{}}}",
            json::ids(&a.adts),
            json::ids(&a.dyns),
            a.param
        ));
    }
    for (tr, c) in &st.coerce {
        lines.push(format!(
            "{{\"k\":\"coerce\",\"tr\":{tr},\"src\":{},\"src_dyn\":{},\"param_in\":{},\"src_opaque\":{}}}",
            json::ids(&c.adts),
            json::ids(&c.dyns),
            json::ids(&c.param_in),
            json::ids(&c.opaques)
        ));
    }
    let mut operands = crate::publication::Bodies::default();
    for s in std::mem::take(&mut st.selected) {
        let operand = (!u.test)
            .then(|| operands.receipt(tcx, st, s.operand))
            .flatten();
        lines.push(format!(
            "{{\"k\":\"sel\",\"from\":{},\"to\":{},\"impl\":{},\"file\":{},\"impl_file\":{},\"line\":{},\"col\":{},\"operand\":{}}}",
            s.from, s.to, s.imp, s.file, s.impl_file, s.line, s.column, json::ids(operand.iter().flatten())
        ));
    }
    for c in std::mem::take(&mut st.calls) {
        let opt = |v: Option<u32>| v.map_or("null".to_string(), |n| n.to_string());
        let operand = (!u.test)
            .then(|| operands.receipt(tcx, st, c.operand))
            .flatten();
        let origin = c.macro_site.map_or_else(String::new, |(line, col)| {
            format!(",\"macro_site\":[{line},{col}]")
        });
        let publication = c.receiver_publication.map_or(String::new(), |name| {
            format!(",\"receiver_publication\":{name}")
        });
        lines.push(format!(
            "{{\"k\":\"call\",\"from\":{},\"to\":{},\"callee\":{},\"file\":{},\"callee_file\":{},\"touch\":{},\"open\":{},\"line\":{},\"col\":{},\"operand\":{}{origin}{publication}}}",
            c.from, opt(c.to), c.callee, c.file, opt(c.callee_file), json::ids(&c.touch), opt(c.open), c.line, c.column, json::ids(operand.iter().flatten())
        ));
    }
    lines.push(format!(
        "{{\"k\":\"lost\",\"adts\":{},\"dyn\":{}}}",
        json::ids(&st.cast_lost.adts),
        json::ids(&st.cast_lost.dyns)
    ));
    lines.extend(st.formatting.iter().map(|witness| witness.line(unit)));
    if !u.test {
        crate::written::write(tcx, st, &mut lines);
        lines.extend(crate::cfg_probe::rows(&u.root, &mut st.names));
    }
    write_rows(u, tcx, st, &lines);
}

pub(crate) fn write_rows(u: &Unit, tcx: TyCtxt<'_>, st: &State, lines: &[String]) {
    let strings = json::texts(st.names.list());
    let scope = u
        .target_source
        .as_deref()
        .filter(|_| !u.test)
        .map(|target| artifact_sources(tcx, &u.root, target));
    let head = [
        build_line(
            u,
            &source_files(tcx, &u.root),
            scope.as_deref().unwrap_or("null"),
        ),
        format!("{{\"k\":\"str\",\"v\":{strings}}}"),
    ];
    // The `end` record counts the lines before it, so a reader finds a cut-off file. The file is
    // written under another name and renamed, so a reader never sees half of it.
    let count = head.len() + lines.len();
    let temporary = format!("{}.tmp", u.file);
    let file = std::fs::File::create(&temporary).unwrap_or_else(|e| fail(&temporary, e));
    let mut w = std::io::BufWriter::new(file);
    for l in head.iter().chain(lines.iter()) {
        writeln!(w, "{l}").unwrap_or_else(|e| fail(&temporary, e));
    }
    writeln!(w, "{{\"k\":\"end\",\"lines\":{count}}}").unwrap_or_else(|e| fail(&temporary, e));
    w.flush().unwrap_or_else(|e| fail(&temporary, e));
    drop(w);
    std::fs::rename(&temporary, &u.file).unwrap_or_else(|e| fail(&u.file, e));
}

fn fail(file: &str, e: std::io::Error) -> ! {
    eprintln!("archkeel-rustc-facts: cannot write {file}: {e}");
    std::process::exit(2);
}
