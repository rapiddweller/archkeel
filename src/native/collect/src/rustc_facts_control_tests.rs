// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `rustc_facts_indirect.rs`. The five controls of the compiler analysis (AD-3415) run the real
// compiler on a workspace crate `toy` and an external library `extlib`, and read the indirect call
// inventory that the receipts give. Each control has a window (the violation) and a door (the valid case).

use super::seal_tests::source_facts;
use super::{real_tools, REAL};
use crate::rustc_facts::tests::scratch;
use std::path::Path;

const EXT: &str = "\
pub fn pull(it: &mut dyn Iterator<Item = u32>) -> Option<u32> {
    it.next()
}
pub fn with_dyn_callback(v: &[u32], f: &mut dyn FnMut(u32)) {
    for x in v {
        f(*x)
    }
}
pub fn with_generic_callback<F: FnMut(u32)>(v: &[u32], mut f: F) {
    for x in v {
        f(*x)
    }
}
";

const TOY: &str = "\
fn named(_x: u32) {}
fn local_dyn(v: &[u32], f: &mut dyn FnMut(u32)) {
    for x in v {
        f(*x)
    }
}
fn local_ptr(v: &[u32], f: fn(u32)) {
    for x in v {
        f(*x)
    }
}
pub fn written_closure(v: &[u32]) -> u32 {
    let mut s = 0;
    local_dyn(v, &mut |x| s += x);
    s
}
pub fn named_function(v: &[u32]) {
    local_ptr(v, named)
}
pub fn erased_passthrough(v: &[u32], cb: &mut dyn FnMut(u32)) {
    local_dyn(v, cb)
}
pub fn external_dyn_inside(v: &[u32]) -> Option<u32> {
    let mut it = v.iter().copied();
    extlib::pull(&mut it)
}
pub fn closure_to_external(v: &[u32]) -> u32 {
    let mut s = 0;
    extlib::with_dyn_callback(v, &mut |x| s += x);
    s
}
pub fn erased_to_external(v: &[u32], cb: &mut dyn FnMut(u32)) {
    extlib::with_dyn_callback(v, cb)
}
pub fn generic_to_external(v: &[u32]) -> u32 {
    let mut s = 0;
    extlib::with_generic_callback(v, |x| s += x);
    s
}
";

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn write_fixture(dir: &Path, external: &Path) {
    write(
        dir,
        "Cargo.toml",
        "[workspace]\nmembers = [\"toy\"]\nresolver = \"2\"\n",
    );
    write(
        dir,
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"extlib\"\nversion = \"0.0.0\"\n\n\
         [[package]]\nname = \"toy\"\nversion = \"0.0.0\"\ndependencies = [\n \"extlib\",\n]\n",
    );
    write(
        dir,
        "toy/Cargo.toml",
        &format!(
            "[package]\nname = \"toy\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nextlib = {{ path = \"{}\" }}\n",
            external.display()
        ),
    );
    write(dir, "toy/src/lib.rs", TOY);
    write(
        external,
        "Cargo.toml",
        "[package]\nname = \"extlib\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    );
    write(external, "src/lib.rs", EXT);
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn the_controls_of_the_compiler_analysis() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let tools = real_tools();
    let (root, outside, store) = (
        scratch("controls-workspace"),
        scratch("controls-external"),
        scratch("controls-cache"),
    );
    let (dir, external) = (
        root.canonicalize().unwrap(),
        outside.canonicalize().unwrap(),
    );
    write_fixture(&dir, &external);
    let manifest = dir.join("Cargo.toml");
    let mut made = tools
        .produce(&dir, &manifest, &store.canonicalize().unwrap())
        .map_err(|error| error.describe())
        .unwrap();
    assert!(made.analysis.runs.iter().all(|run| run.complete));
    let facts = source_facts(&dir);
    let checked = crate::rustc_facts_preparation::recheck_published(&mut made, &dir);
    let verified = crate::rustc_facts_preparation::accept_published(&mut made, checked);
    let (calls, _) = crate::rustc_facts::read_indirect(Some(&made), &facts, &dir, &verified);
    // Coverage is the compiler units: Cargo reported one unit for the member, and one receipt names it.
    for run in &made.analysis.runs {
        let files: Vec<_> = std::fs::read_dir(&run.run.dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".jsonl"))
            .collect();
        assert_eq!(run.run.units.len(), 1, "{}", run.run.config.cfg_name());
        assert_eq!(files, [format!("{}.jsonl", run.run.units[0])]);
    }
    assert!(calls.complete);
    // Windows and handovers are visible in workspace code only. The dynamic dispatch inside `extlib`
    // (`pull`, `with_dyn_callback`) is not a site of the workspace.
    assert!(calls
        .sites
        .iter()
        .all(|site| site.site.file == "toy/src/lib.rs"));
    let found: std::collections::BTreeMap<u64, Vec<_>> =
        calls
            .sites
            .iter()
            .fold(Default::default(), |mut map, site| {
                map.entry(site.site.line)
                    .or_default()
                    .extend(site.kinds.iter().copied());
                map
            });
    use archkeel_facts::indirect_calls::IndirectKind::{CallbackHandover, FnPointer, Virtual};
    let line_of = |needle: &str| {
        u64::try_from(TOY.lines().position(|line| line.contains(needle)).unwrap()).unwrap() + 1
    };
    let expected = [
        // The call inside a local function that takes a dyn or fn-pointer callback: a window.
        (line_of("f(*x)"), vec![Virtual]),
        (
            TOY.lines()
                .enumerate()
                .filter(|(_, l)| l.contains("f(*x)"))
                .nth(1)
                .map(|(n, _)| n as u64 + 1)
                .unwrap(),
            vec![FnPointer],
        ),
        // An erased callback handed over (to local code and to the external library): a window.
        (line_of("local_dyn(v, cb)"), vec![CallbackHandover]),
        (
            line_of("extlib::with_dyn_callback(v, cb)"),
            vec![CallbackHandover],
        ),
        // A `&mut dyn Iterator` handed to the external library: a window at the workspace call.
        (line_of("extlib::pull(&mut it)"), vec![CallbackHandover]),
    ];
    let expected: std::collections::BTreeMap<_, _> = expected.into_iter().collect();
    assert_eq!(found, expected, "{:?}", calls.sites);
    // The doors: a written closure, a named function and a generic callback leave no handover site.
    for door in [
        "local_dyn(v, &mut |x| s += x)",
        "local_ptr(v, named)",
        "extlib::with_dyn_callback(v, &mut |x| s += x)",
        "extlib::with_generic_callback(v, |x| s += x)",
    ] {
        assert!(!found.contains_key(&line_of(door)), "{door}");
    }
}
