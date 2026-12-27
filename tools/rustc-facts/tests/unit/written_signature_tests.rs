// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::state::State;
use rustc_middle::ty::TyCtxt;

struct Signatures {
    root: String,
    rows: Vec<String>,
}

impl rustc_driver::Callbacks for Signatures {
    fn after_analysis<'tcx>(
        &mut self,
        _: &rustc_interface::interface::Compiler,
        tcx: TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
        let mut state = State::new(self.root.clone(), self.root.clone());
        super::super::write(tcx, &mut state, &mut self.rows, false);
        rustc_driver::Compilation::Stop
    }
}

#[test]
fn compiler_reads_signature_paths_and_the_standard_result() {
    let directory = std::env::temp_dir().join(format!("ak-signatures-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let directory = directory.canonicalize().unwrap();
    let file = directory.join("signatures.rs");
    std::fs::write(
        &file,
        "\
pub struct Outcome;
pub struct Item { pub value: i64 }
pub const LIMIT: usize = 0;
impl Item { pub const MAX: u32 = 1; }
pub trait Bounds { const MIN: i32; }
pub enum Event { Tick(u64), Move { x: i16 } }
pub async fn pair() -> (bool, &'static [u8]) { (true, &[]) }
pub fn collect<F>(_: &Outcome, _: F) -> Vec<Outcome> { Vec::new() }
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
pub fn maps(_: BTreeMap<u8, HashSet<bool>>) -> Option<HashMap<String, BTreeSet<u8>>> { None }
pub trait Service { fn get() -> std::result::Result<Outcome, String>; }
pub enum Result<T, E> { Ok(T), Err(E) }
pub fn custom() -> Result<Outcome, String> { Result::Ok(Outcome) }
",
    )
    .unwrap();
    let sysroot = std::process::Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()
        .unwrap();
    assert!(sysroot.status.success());
    let sysroot = String::from_utf8(sysroot.stdout).unwrap();
    let mut output = Signatures {
        root: format!("{}/", directory.display()),
        rows: Vec::new(),
    };
    rustc_driver::run_compiler(
        &[
            "rustc".to_owned(),
            file.display().to_string(),
            "--crate-type=lib".to_owned(),
            "--edition=2021".to_owned(),
            format!("--sysroot={}", sysroot.trim()),
        ],
        &mut output,
    );
    let row = |text: &str| {
        output
            .rows
            .iter()
            .find(|row| row.contains("\"k\":\"signature_type\"") && row.contains(text))
            .unwrap_or_else(|| panic!("no signature type for {text}"))
    };
    assert!(row("\"text\":\"&Outcome\"").contains("\"binding\":\"source\""));
    assert!(row("\"text\":\"Vec<Outcome>\"").contains("\"binding\":\"source\""));
    assert!(row("\"text\":\"F\"").contains("\"cause\":\"generic_parameter\""));
    assert!(row("\"text\":\"i64\"").contains("\"target\":\"i64\""));
    assert!(row("\"text\":\"usize\"").contains("\"target\":\"usize\""));
    for kind in ["u32", "i32", "u64", "i16"] {
        assert!(row(&format!(r#""text":"{kind}""#)).contains(&format!(r#""target":"{kind}""#)));
    }
    let pair = row("\"text\":\"(bool, &'static [u8])\"");
    for kind in ["tuple", "bool", "slice", "u8"] {
        assert!(pair.contains(&format!(r#""target":"{kind}""#)), "{pair}");
    }
    let standard = row("\"text\":\"std::result::Result<Outcome, String>\"");
    assert!(standard.contains("\"error_index\":1"));
    for (text, names) in [
        ("Vec<Outcome>", &["Vec"][..]),
        (
            "std::result::Result<Outcome, String>",
            &["Result", "String"],
        ),
        ("BTreeMap<u8, HashSet<bool>>", &["BTreeMap", "HashSet"]),
        (
            "Option<HashMap<String, BTreeSet<u8>>>",
            &["Option", "HashMap", "BTreeSet"],
        ),
    ] {
        let receipt = row(text);
        for name in names {
            assert!(
                receipt.contains(&format!(r#""binding":"builtin","target":"{name}""#)),
                "{receipt}"
            );
        }
    }
    let custom = row("\"text\":\"Result<Outcome, String>\"");
    assert!(!custom.contains("\"error_index\":1"));
    assert!(!custom.contains("\"target\":\"Result\""));
}
