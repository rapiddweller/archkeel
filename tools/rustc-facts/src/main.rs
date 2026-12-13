// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rustc driver of ArchKeel: write compiler bindings for one Cargo unit.
//!
//! Cargo calls it as `RUSTC_WORKSPACE_WRAPPER`: the first argument is the path of `rustc`.
//! The collector gives the binding through the environment: `AK_FACTS_DIR`, `AK_FACTS_CFG`,
//! `AK_FACTS_DRIVER_SHA256`, `AK_FACTS_LOCK_SHA256` and `AK_FACTS_ROOT`. The digest binds each receipt to this driver source.

#![feature(rustc_private)]
extern crate rustc_ast;
extern crate rustc_crate_store;
extern crate rustc_driver;
extern crate rustc_errors;
extern crate rustc_hir;
extern crate rustc_hir_analysis;
extern crate rustc_interface;
extern crate rustc_metadata;
extern crate rustc_middle;
extern crate rustc_parse;
extern crate rustc_session;
extern crate rustc_span;
extern crate rustc_structures;

mod body;
mod call_sources;
mod cfg_probe;
mod items;
mod json;
mod names;
mod out;
mod resolved;
mod state;
mod test_registration;
mod windows;
mod written;

use rustc_driver::Compilation;
use rustc_interface::interface::Compiler;
use rustc_middle::ty::TyCtxt;

struct Driver {
    unit: out::Unit,
    parsed_files: cfg_probe::ParsedFiles,
    binary_files: cfg_probe::BinaryFiles,
    state: state::State,
    test_registrations: Vec<test_registration::Registration>,
}

impl rustc_driver::Callbacks for Driver {
    fn config(&mut self, config: &mut rustc_interface::interface::Config) {
        config.file_loader = Some(Box::new(cfg_probe::SourceLoader(
            self.parsed_files.clone(),
            self.binary_files.clone(),
        )));
    }

    fn after_expansion<'tcx>(&mut self, _c: &Compiler, tcx: TyCtxt<'tcx>) -> Compilation {
        if self.unit.test && self.unit.exclude_test_registrations {
            self.test_registrations = test_registration::match_unit(tcx).unwrap_or_default();
        }
        Compilation::Continue
    }

    fn after_analysis<'tcx>(&mut self, _c: &Compiler, tcx: TyCtxt<'tcx>) -> Compilation {
        // A verified member tells the later runs that its crate id is workspace code. Cargo starts a dependent
        // only when the metadata of its dependency is there, and that comes after this callback.
        let id = tcx.stable_crate_id(rustc_hir::def_id::LOCAL_CRATE).as_u64();
        let marker = format!("{}/{id:016x}", self.unit.registry);
        std::fs::write(&marker, "").unwrap_or_else(|e| out::fail(&marker, e));
        let state = &mut self.state;
        if self.unit.indirect_calls {
            let mut doors = Vec::new();
            let handovers = written::write(tcx, state, &mut doors, true);
            let mut sites = windows::read(tcx, state, handovers, self.unit.analysis_written);
            if self.unit.analysis_written {
                sites.extend(doors);
            }
            out::write_rows(
                &self.unit,
                tcx,
                state,
                &sites,
                &self.parsed_files,
                &self.binary_files,
            );
            return Compilation::Continue;
        }
        if !self.unit.test {
            cfg_probe::inspect(tcx, &self.unit.root, &self.parsed_files);
        }
        out::write(
            &self.unit,
            tcx,
            state,
            &self.test_registrations,
            &self.parsed_files,
            &self.binary_files,
        );
        Compilation::Continue
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("archkeel-rustc-facts: Cargo gives the path of rustc as the first argument");
        std::process::exit(2);
    }
    let rustc = args.remove(1);
    let probe = args
        .iter()
        .any(|a| a == "-vV" || a == "--print" || a.starts_with("--print="));
    if probe {
        let mut plain = rustc_driver::TimePassesCallbacks::default();
        rustc_driver::run_compiler(&args, &mut plain);
        return;
    }
    let Some(mut unit) = out::Unit::new(&rustc, &args) else {
        eprintln!("archkeel-rustc-facts: the environment is incomplete");
        std::process::exit(2);
    };
    // The sysroot is the one of the `rustc` that Cargo chose.
    if !args.iter().any(|a| a.starts_with("--sysroot")) {
        args.push(format!("--sysroot={}", out::sysroot(&rustc)));
    }
    // The file hash must be SHA-256. The flag is unstable, so only this process gets RUSTC_BOOTSTRAP.
    std::env::set_var("RUSTC_BOOTSTRAP", "1");
    args.push("-Zsrc-hash-algorithm=sha256".to_string());
    // A source file outside the root would get an absolute path that no scan path can match.
    let main_file = args
        .iter()
        .find(|a| !a.starts_with('-') && a.ends_with(".rs"));
    if let Some(file) = main_file
        .map(|f| items::absolute(f))
        .filter(|f| !f.starts_with(&unit.root))
    {
        eprintln!(
            "archkeel-rustc-facts: the source {file} is outside the scan root {}",
            unit.root
        );
        std::process::exit(2);
    }
    // The wrapper runs for workspace members only. A run that is no verified member makes no facts.
    let mut state = state::State::new(unit.root.clone(), unit.registry.clone());
    if main_file
        .and_then(|file| unit.bind_member(file, &mut state))
        .is_none()
    {
        eprintln!(
            "archkeel-rustc-facts: this crate has no unambiguous target in a workspace member"
        );
        std::process::exit(2);
    }
    let name = unit.krate.clone();
    rustc_driver::run_compiler(
        &args,
        &mut Driver {
            unit,
            parsed_files: Default::default(),
            binary_files: Default::default(),
            state,
            test_registrations: Vec::new(),
        },
    );
    eprintln!("archkeel-rustc-facts: completed unit {name}");
}
