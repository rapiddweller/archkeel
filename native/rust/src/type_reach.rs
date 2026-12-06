// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Verify the compiler receipts against the source snapshot.
//!
//! The rustc driver writes one JSON-lines file for each Cargo unit and configuration. The first line
//! is a `build` record: the schema number, the text of `rustc -vV`, the SHA-256 of the driver source,
//! the target triple, the configuration, the SHA-256 of `Cargo.lock`, and the SHA-256 that rustc made of
//! each source file it read. The last line is an `end` record with the number of lines before it.
//! This module reads these two lines. A later stage reads the other records.
//!
//! Cargo names the units, and each needs one file. A missing file, a cut-off file, a `--cfg` that is no
//! feature or a hash that differs is a refusal that names the field. A scanned file that no unit read is
//! not a mismatch. The written inventory records coverage separately.

use crate::type_reach_facts::Facts;
use archkeel_facts::type_reach::{
    AnalysisReceipts, CompilerReceipts, Config, FactsRefusal, Field, RefusalCause, Unavailable,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type VerifiedAnalysis = (Config, BTreeMap<String, String>);

/// The binding that the scan expects of every unit of one configuration.
pub struct Expected<'a> {
    /// The text of `rustc -vV` of the pinned toolchain.
    pub rustc: &'a str,
    /// The SHA-256 of the driver source.
    pub driver_sha256: &'a str,
    /// The target triple of the build.
    pub target_triple: &'a str,
    /// The configuration of the facts.
    pub config: &'a Config,
    /// The SHA-256 of `Cargo.lock`.
    pub cargo_lock_sha256: &'a str,
    /// The units that `cargo check` reported: each needs one facts file `<unit>.jsonl`.
    pub units: &'a [String],
    /// The directory of each workspace member, relative to the scan root, with a closing slash. A facts file
    /// that lists a scanned source file under none of them read the code of a crate that is no member.
    pub members: &'a [String],
    /// Whether the scan excludes the written tests that own the generated registrations.
    pub excludes_tests: bool,
}

/// The schema numbers of the ordinary and test-excluding facts files.
const SCHEMA: u64 = 1;
const TEST_SCOPE_SCHEMA: u64 = 2;

impl Expected<'_> {
    /// Check the facts of each expected unit against the scan. `files` pairs a unit with the text of
    /// its file; a file of another unit is ignored. `scanned` maps the path of each scanned `.rs`
    /// file to its SHA-256.
    #[cfg(test)]
    fn verify(
        &self,
        files: &[(String, String)],
        scanned: &BTreeMap<String, String>,
    ) -> Result<(), Unavailable> {
        verify(files, self, scanned)
    }

    /// Read the file `<unit>.jsonl` of each expected unit from `dir`, then check them.
    fn verify_dir(
        &self,
        dir: &Path,
        scanned: &BTreeMap<String, String>,
    ) -> Result<(), Unavailable> {
        let mut files = Vec::new();
        for unit in self.units {
            let text = std::fs::read_to_string(dir.join(format!("{unit}.jsonl")))
                .map_err(|_| mismatch(Field::Unit(unit.clone())))?;
            files.push((unit.clone(), text));
        }
        verify(&files, self, scanned)
    }
}

fn mismatch(field: Field) -> Unavailable {
    Unavailable::BindingMismatch(field)
}

fn same(build: &Value, key: &str, want: &str, field: Field) -> Result<(), Unavailable> {
    match build.get(key).and_then(Value::as_str) {
        Some(got) if got.trim() == want.trim() => Ok(()),
        _ => Err(mismatch(field)),
    }
}

/// One `[path, sha256]` pair of the `files` list.
fn pair(entry: &Value) -> Option<(&str, &str)> {
    let row = entry.as_array()?;
    Some((row.first()?.as_str()?, row.get(1)?.as_str()?))
}

/// The last line is `{"k":"end","lines":N}` and N lines come before it: the file is not cut off.
fn complete(unit: &str, text: &str) -> Result<(), Unavailable> {
    let lines: Vec<&str> = text.lines().collect();
    let end: Option<Value> = lines
        .last()
        .and_then(|line| serde_json::from_str(line).ok());
    let counted = end
        .filter(|end| end.get("k").and_then(Value::as_str) == Some("end"))
        .and_then(|end| end.get("lines").and_then(Value::as_u64));
    match counted {
        Some(count) if count + 1 == lines.len() as u64 => Ok(()),
        _ => Err(mismatch(Field::End(unit.to_string()))),
    }
}

/// Every `--cfg` of the build is a Cargo feature: no flag of another source made the cfg.
fn features_only(build: &Value) -> Result<(), Unavailable> {
    let cfgs = build.get("cfg_args").and_then(Value::as_array);
    let clean = cfgs.is_some_and(|all| {
        all.iter().all(|cfg| {
            cfg.as_str()
                .is_some_and(|text| text.starts_with("feature="))
        })
    });
    if clean {
        Ok(())
    } else {
        Err(mismatch(Field::CfgArgs))
    }
}

fn check_unit(
    (unit, text): (&str, &str),
    want: &Expected<'_>,
    scanned: &BTreeMap<String, String>,
) -> Result<(), Unavailable> {
    complete(unit, text)?;
    let line = text.lines().next().unwrap_or_default();
    let build: Value = serde_json::from_str(line).map_err(|_| mismatch(Field::Build))?;
    if build.get("k").and_then(Value::as_str) != Some("build") {
        return Err(mismatch(Field::Build));
    }
    let schema = match build.get("exclude_test_registrations").map(Value::as_bool) {
        None | Some(Some(false)) => SCHEMA,
        Some(Some(true)) if want.excludes_tests => TEST_SCOPE_SCHEMA,
        _ => return Err(mismatch(Field::TestScope)),
    };
    if build.get("schema").and_then(Value::as_u64) != Some(schema) {
        return Err(mismatch(Field::Schema));
    }
    same(&build, "unit", unit, Field::Unit(unit.to_string()))?;
    same(&build, "rustc", want.rustc, Field::Rustc)?;
    same(
        &build,
        "driver_sha256",
        want.driver_sha256,
        Field::DriverSha256,
    )?;
    same(
        &build,
        "target_triple",
        want.target_triple,
        Field::TargetTriple,
    )?;
    same(&build, "cfg", &want.config.cfg_name(), Field::Cfg)?;
    same(
        &build,
        "cargo_lock_sha256",
        want.cargo_lock_sha256,
        Field::CargoLockSha256,
    )?;
    features_only(&build)?;
    let test = unit.ends_with("-test");
    if build.get("test").and_then(Value::as_bool) != Some(test) {
        return Err(mismatch(Field::Build));
    }
    let files = build
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| mismatch(Field::Build))?;
    for entry in files {
        let (path, sha) = pair(entry).ok_or_else(|| mismatch(Field::Build))?;
        if scanned.contains_key(path)
            && !want
                .members
                .iter()
                .any(|dir| path.starts_with(dir.as_str()))
        {
            return Err(mismatch(Field::NonMember(path.to_string())));
        }
        if scanned.get(path).is_some_and(|scan| scan != sha) {
            return Err(mismatch(Field::SourceFile(path.to_string())));
        }
    }
    Ok(())
}

fn verify(
    files: &[(String, String)],
    want: &Expected<'_>,
    scanned: &BTreeMap<String, String>,
) -> Result<(), Unavailable> {
    if want.units.is_empty() {
        return Err(mismatch(Field::Build));
    }
    for unit in want.units {
        let found = files.iter().find(|(name, _)| name == unit);
        let (name, text) = found.ok_or_else(|| mismatch(Field::Unit(unit.clone())))?;
        check_unit((name, text), want, scanned)?;
    }
    Ok(())
}

/// The verified written facts and their host target, or the cause that prevents their use.
pub type Announced = Option<Result<(Vec<Facts>, String), FactsRefusal>>;

/// Verify compiler receipts against the source bytes read in this scan.
pub(crate) fn announced(
    receipts: Option<Result<&CompilerReceipts, &FactsRefusal>>,
    analysis: &[VerifiedAnalysis],
    excludes_tests: bool,
    scanned: impl FnOnce() -> BTreeMap<String, String>,
) -> Announced {
    Some(
        receipts?
            .map_err(Clone::clone)
            .and_then(|receipts| read_receipts(receipts, analysis, &scanned(), excludes_tests)),
    )
}

fn read_receipts(
    receipts: &CompilerReceipts,
    verified_analysis: &[VerifiedAnalysis],
    scanned: &BTreeMap<String, String>,
    excludes_tests: bool,
) -> Result<(Vec<Facts>, String), FactsRefusal> {
    let CompilerReceipts {
        rustc,
        driver_sha256,
        target_triple,
        cargo_lock_sha256,
        members,
        runs,
        analysis,
    } = receipts;
    let mut all = Vec::new();
    let mut checked = BTreeSet::new();
    for run in runs {
        let want = Expected {
            rustc,
            driver_sha256,
            target_triple,
            config: &run.config,
            cargo_lock_sha256,
            units: &run.units,
            members,
            excludes_tests,
        };
        let name = run.config.cfg_name();
        checked.insert(name.clone());
        want.verify_dir(&run.dir, scanned)
            .map_err(|why| why.refusal())?;
        let mut facts = Facts::load_dir(&run.dir, &run.units).ok_or_else(|| FactsRefusal {
            cause: RefusalCause::FactsUnreadable,
            site: Some(name.clone()),
            message: "the facts cannot be read".to_owned(),
        })?;
        facts.configuration = run.config.clone();
        facts.analysis_matrix_complete = analysis.complete;
        facts.analysis_written = analysis_written(analysis, verified_analysis, &want, scanned);
        all.push(facts);
    }
    if all.is_empty() {
        return Err(FactsRefusal::new(
            RefusalCause::NoConfiguration,
            "the compiler receipts name no configuration",
        ));
    }
    let sha = |text: &str| text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit());
    for (valid, field) in [
        (rustc.starts_with("rustc "), Field::Rustc),
        (!target_triple.is_empty(), Field::TargetTriple),
        (sha(driver_sha256), Field::DriverSha256),
        (sha(cargo_lock_sha256), Field::CargoLockSha256),
        (
            !members.is_empty()
                && members
                    .iter()
                    .all(|dir| dir.is_empty() || dir.ends_with('/')),
            Field::Build,
        ),
        (
            archkeel_facts::type_reach::matrix()
                .iter()
                .all(|config| checked.contains(&config.cfg_name())),
            Field::Cfg,
        ),
    ] {
        if !valid {
            return Err(mismatch(field).refusal());
        }
    }
    Ok((all, target_triple.clone()))
}

/// The compiler analysis (release profile) and the check configurations can see different doors under
/// `cfg(debug_assertions)`.
fn analysis_written(
    analysis: &AnalysisReceipts,
    verified_analysis: &[VerifiedAnalysis],
    checked: &Expected<'_>,
    scanned: &BTreeMap<String, String>,
) -> Option<crate::type_reach_written::Written> {
    let mut matching = analysis
        .runs
        .iter()
        .filter(|entry| &entry.run.config == checked.config);
    let entry = matching.next()?;
    let units = &entry.run.units;
    if !entry.complete
        || matching.next().is_some()
        || units.iter().any(|name| {
            name.is_empty()
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
    {
        return None;
    }
    let expected = Expected {
        units,
        excludes_tests: false,
        ..*checked
    };
    let mut matching = verified_analysis
        .iter()
        .filter(|item| item.0 == entry.run.config);
    let verified = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    let files: Vec<_> = verified
        .1
        .iter()
        .map(|(name, text)| (name.clone(), text.clone()))
        .collect();
    verify(&files, &expected, scanned).ok()?;
    if !files.iter().all(|(_, text)| unit_wrote_written(text)) {
        return None;
    }
    let mut facts = Facts::default();
    for (_, text) in &files {
        facts.absorb(text)?;
    }
    let written = facts.written;
    written.has_modules().then_some(written)
}

/// The inventory row of the unit states that it wrote the written inventory. A unit that did not leaves the
/// written coverage of the configuration partial, also when another unit wrote its rows.
fn unit_wrote_written(text: &str) -> bool {
    text.lines()
        .find(|line| line.starts_with("{\"k\":\"indirect_inventory\""))
        .and_then(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .is_some_and(|row| row["written"] == true)
}

#[cfg(test)]
#[path = "type_reach_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "type_reach_real_tests.rs"]
mod real_tests;
