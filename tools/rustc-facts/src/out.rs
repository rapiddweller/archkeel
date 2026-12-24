// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts file of one unit: the `build` line, the string table and the records (AD-1047).
//!
//! The file is JSON lines. Every id is an index in the string table of the same file.
//! Schema 1:
//!
//! - `build`: `schema`, `crate`, `unit`, `test`, `target_kind`, `crate_types`, `rustc` (the text of `rustc -vV`),
//!   `driver_sha256`, `target_triple`, `cfg`, `cfg_args`, `cargo_lock_sha256`, and `files`:
//!   `[[path, sha256]]` for each source file that rustc read, with the hash that rustc made.
//!   `artifact_sources` holds the root and `[[name, file]]` of its direct modules after expansion.
//! - `str`: `v`, the string table. `end`: `lines`, the number of lines before it; always the last line.
//! - `door_bindings`, `door_site`, `door_unlocated`, `cfg_gate`: the written inventory.
//! - `macro_call`: a written macro call and what the walk found in its expansion (`written_macro.rs`).
//! - `test_registration`: a written test bound to the generated registry for AD-2010.
//! - The compiler analysis pass also records indirect call sites (AD-2260, AD-3415).

use crate::state::State;
use crate::{items, json};
use rustc_middle::ty::TyCtxt;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// The schema number. The reader refuses any other number.
const SCHEMA: u32 = 1;
const TEST_SCOPE_SCHEMA: u32 = 2;

/// What the driver knows about its unit before it compiles.
pub(crate) struct Unit {
    pub(crate) indirect_calls: bool,
    pub(crate) navigation_calls: bool,
    pub(crate) analysis_written: bool,
    pub(crate) root: String,
    member_dir: Option<String>,
    target_source: Option<String>,
    target_role: TargetRole,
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

#[derive(Clone, Copy)]
enum TargetRole {
    Binary,
    BuildScript,
    Test,
    Other,
}

impl TargetRole {
    fn word(self) -> &'static str {
        match self {
            Self::Binary => "bin",
            Self::BuildScript => "build_script",
            Self::Test => "test",
            Self::Other => "other",
        }
    }
}

fn member_targets(text: &str) -> BTreeMap<String, BTreeMap<String, TargetRole>> {
    let mut found: BTreeMap<String, BTreeMap<String, TargetRole>> = BTreeMap::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let (dir, file, role) = match fields.as_slice() {
            [dir, file, "bin"] => (dir, file, TargetRole::Binary),
            [dir, file, "build_script"] => (dir, file, TargetRole::BuildScript),
            [dir, file, "test"] => (dir, file, TargetRole::Test),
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
        let role = *self.members.get(&dir)?.get(&file)?;
        self.target_role = if self.test { TargetRole::Test } else { role };
        self.member_dir = Path::new(&dir)
            .strip_prefix(&self.root)
            .ok()
            .map(|path| path.to_string_lossy().replace('\\', "/"));
        self.target_source = file.strip_prefix(&self.root).map(str::to_owned);
        if matches!(role, TargetRole::Binary | TargetRole::BuildScript) {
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
            navigation_calls: env("AK_FACTS_NAVIGATION_CALLS").as_deref() == Some("1"),
            analysis_written: env("AK_FACTS_ANALYSIS_WRITTEN").as_deref() != Some("0"),
            indirect_calls: env("AK_FACTS_INDIRECT_CALLS").as_deref() == Some("1")
                && !test
                && args.iter().any(|arg| {
                    // `cargo check` compiles a workspace library with `--emit=metadata`, and a
                    // build script with `--emit=link`: each has one analysis run.
                    arg.starts_with("--emit=")
                        && arg.split(',').any(|part| {
                            matches!(
                                part,
                                "link" | "metadata" | "--emit=link" | "--emit=metadata"
                            )
                        })
                }),
            root: canonical_root(&env("AK_FACTS_ROOT")?),
            member_dir: None,
            target_source: None,
            target_role: TargetRole::Other,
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
    let member = u
        .member_dir
        .as_deref()
        .map_or_else(|| "null".to_owned(), json::text);
    format!(
        "{{\"k\":\"build\",\"schema\":{schema},\"crate\":{},\"unit\":{},\"member_dir\":{member},\"test\":{},\"target_kind\":{},\"exclude_test_registrations\":{},\"navigation_calls\":{},\"crate_types\":{},\"rustc\":{},\"driver_sha256\":{},\"target_triple\":{},\"cfg\":{},\"cfg_args\":{},\"cargo_lock_sha256\":{},\"files\":[{}],\"artifact_sources\":{artifact_sources}}}",
        json::text(&u.krate),
        json::text(&u.stem),
        u.test,
        json::text(u.target_role.word()),
        u.exclude_test_registrations,
        u.navigation_calls,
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
fn source_files(
    tcx: TyCtxt<'_>,
    root: &str,
    parsed: &crate::cfg_probe::ParsedFiles,
    binaries: &crate::cfg_probe::BinaryFiles,
) -> Vec<(String, String)> {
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
    let parsed = parsed.lock().unwrap_or_else(|_| {
        fail(
            "source files",
            std::io::Error::other("source lock is poisoned"),
        )
    });
    let binaries = binaries.lock().unwrap_or_else(|_| {
        fail(
            "binary files",
            std::io::Error::other("binary lock is poisoned"),
        )
    });
    for (path, hash) in binaries.iter() {
        let name = items::relative(root, &path.display().to_string());
        let hash = hash.to_string();
        let hash = hash.strip_prefix("sha256=").unwrap_or(&hash).to_owned();
        let text_read = parsed
            .iter()
            .any(|file| items::absolute(&file.display().to_string()) == path.display().to_string());
        let mut found = false;
        for (file, observed) in &mut files {
            if *file == name {
                if text_read && *observed != hash {
                    fail(
                        &name,
                        std::io::Error::other("source changed during compilation"),
                    );
                }
                *observed = hash.clone();
                found = true;
            }
        }
        if !found {
            files.push((name, hash));
        }
    }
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
pub(crate) fn write(
    u: &Unit,
    tcx: TyCtxt<'_>,
    st: &mut State,
    registrations: &[crate::test_registration::Registration],
    parsed: &crate::cfg_probe::ParsedFiles,
    binaries: &crate::cfg_probe::BinaryFiles,
) {
    let mut lines: Vec<String> = Vec::new();
    if !registrations.is_empty() {
        let unit = st.names.text(&u.stem);
        for entry in registrations {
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
    crate::written::write(tcx, st, &mut lines, false);
    if u.navigation_calls {
        lines.extend(crate::call_sources::read(tcx, st));
    }
    if !u.test {
        lines.extend(crate::cfg_probe::rows(&u.root, &mut st.names));
    }
    write_rows(u, tcx, st, &lines, parsed, binaries);
}

pub(crate) fn write_rows(
    u: &Unit,
    tcx: TyCtxt<'_>,
    st: &State,
    lines: &[String],
    parsed: &crate::cfg_probe::ParsedFiles,
    binaries: &crate::cfg_probe::BinaryFiles,
) {
    let strings = json::texts(st.names.list());
    let scope = u
        .target_source
        .as_deref()
        .filter(|_| !u.test)
        .map(|target| artifact_sources(tcx, &u.root, target));
    let head = [
        build_line(
            u,
            &source_files(tcx, &u.root, parsed, binaries),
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

pub(crate) fn fail(file: &str, e: std::io::Error) -> ! {
    eprintln!("archkeel-rustc-facts: cannot write {file}: {e}");
    std::process::exit(2);
}
