// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Verify the compiler receipts against the source tree.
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
use archkeel_facts::indirect_calls::inventory_written;
use archkeel_facts::type_reach::{
    AnalysisReceipts, CompilerReceipts, Config, FactsRefusal, Field, RefusalCause, Unavailable,
};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(crate) type VerifiedAnalysis = (Config, BTreeMap<String, String>);

/// A listed source without a current digest cannot prove a receipt. An unlisted path may be generated.
type Scanned = BTreeMap<String, Option<String>>;

/// The binding that the scan expects of every unit of one configuration.
pub(crate) struct Expected<'a> {
    /// The text of `rustc -vV` of the pinned toolchain.
    pub(crate) rustc: &'a str,
    /// The SHA-256 of the driver source.
    pub(crate) driver_sha256: &'a str,
    /// The target triple of the build.
    pub(crate) target_triple: &'a str,
    /// The configuration of the facts.
    pub(crate) config: &'a Config,
    /// The SHA-256 of `Cargo.lock`.
    pub(crate) cargo_lock_sha256: &'a str,
    /// The units that `cargo check` reported: each needs one facts file `<unit>.jsonl`.
    pub(crate) units: &'a [String],
    /// The directory of each workspace member, relative to the scan root, with a closing slash. A facts file
    /// that lists a scanned source file under none of them read the code of a crate that is no member.
    pub(crate) members: &'a [String],
    /// Whether the scan excludes the written tests that own the generated registrations.
    pub(crate) excludes_tests: bool,
    pub(crate) navigation: bool,
}

/// The schema numbers of the ordinary and test-excluding facts files.
const SCHEMA: u64 = 1;
const TEST_SCOPE_SCHEMA: u64 = 2;

enum UnitFiles<'a> {
    Check(&'a Path),
    Loaded(&'a BTreeMap<String, String>),
}

impl Expected<'_> {
    /// Bind and consume the same bytes. Publish nothing until every expected unit succeeds.
    fn read(&self, scanned: &Scanned, files: UnitFiles<'_>) -> Result<Facts, FactsRefusal> {
        if self.units.is_empty() {
            return Err(mismatch(Field::Build).refusal());
        }
        let mut facts = Facts {
            configuration: self.config.clone(),
            ..Facts::default()
        };
        let mut seen = BTreeSet::new();
        let mut checked_files = BTreeSet::new();
        for unit in self.units {
            let missing = || mismatch(Field::Unit(unit.clone())).refusal();
            if !seen.insert(unit) {
                return Err(missing());
            }
            let text: Cow<'_, str> = match files {
                UnitFiles::Check(dir) => Cow::Owned(
                    std::fs::read_to_string(dir.join(format!("{unit}.jsonl")))
                        .map_err(|_| missing())?,
                ),
                UnitFiles::Loaded(files) => Cow::Borrowed(files.get(unit).ok_or_else(missing)?),
            };
            let build =
                check_unit((unit, text.as_ref()), self, scanned).map_err(|why| why.refusal())?;
            if build.get("navigation_calls").and_then(Value::as_bool) == Some(true) {
                checked_files.extend(
                    build["files"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(pair)
                        .filter(|(path, _)| scanned.contains_key(*path))
                        .map(|(path, _)| path.to_owned()),
                );
            }
            facts
                .absorb(&build, text.lines().skip(1))
                .ok_or_else(|| FactsRefusal {
                    cause: RefusalCause::FactsUnreadable,
                    site: Some(self.config.cfg_name()),
                    message: "the facts cannot be read".to_owned(),
                })?;
        }
        facts
            .compiler_calls
            .retain(|call| call.covered(&checked_files));
        Ok(facts)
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
    let [path, digest] = entry.as_array()?.as_slice() else {
        return None;
    };
    Some((path.as_str()?, digest.as_str()?))
}

/// The last line is `{"k":"end","lines":N}` and N lines come before it: the file is not cut off.
fn complete(unit: &str, text: &str) -> Result<(), Unavailable> {
    let mut lines = text.lines();
    let end: Option<Value> = lines
        .next_back()
        .and_then(|line| serde_json::from_str(line).ok());
    let counted = end
        .filter(|end| end.get("k").and_then(Value::as_str) == Some("end"))
        .and_then(|end| end.get("lines").and_then(Value::as_u64));
    match counted {
        Some(count) if count == lines.count() as u64 => Ok(()),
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
    scanned: &Scanned,
) -> Result<Value, Unavailable> {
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
    let navigation = build.get("navigation_calls").and_then(Value::as_bool) == Some(true);
    if navigation != want.navigation {
        return Err(mismatch(Field::CfgArgs));
    }
    if navigation {
        // This is an observed host build. Cargo can add cfgs emitted by a build script.
        // Its call records are withheld from the architecture rule inputs.
        if !build["cfg_args"]
            .as_array()
            .is_some_and(|args| args.iter().all(Value::is_string))
        {
            return Err(mismatch(Field::CfgArgs));
        }
    } else {
        features_only(&build)?;
    }
    let test = unit.ends_with("-test");
    if build.get("test").and_then(Value::as_bool) != Some(test) {
        return Err(mismatch(Field::Build));
    }
    if let Some(member) = build.get("member_dir").filter(|value| !value.is_null()) {
        let member = member.as_str().ok_or_else(|| mismatch(Field::Build))?;
        if !want
            .members
            .iter()
            .any(|dir| dir.trim_end_matches('/') == member)
        {
            return Err(mismatch(Field::NonMember(member.to_owned())));
        }
    }
    let files = build
        .get("files")
        .and_then(Value::as_array)
        .filter(|files| !files.is_empty())
        .ok_or_else(|| mismatch(Field::Build))?;
    for entry in files {
        let (path, sha) = pair(entry).ok_or_else(|| mismatch(Field::Build))?;
        let Some(digest) = scanned.get(path) else {
            continue;
        };
        if !want
            .members
            .iter()
            .any(|dir| path.starts_with(dir.as_str()))
        {
            return Err(mismatch(Field::NonMember(path.to_string())));
        }
        if digest.as_deref() != Some(sha) {
            return Err(mismatch(Field::SourceFile(path.to_string())));
        }
    }
    Ok(build)
}

/// The verified written facts and their host target, or the cause that prevents their use.
pub(crate) type Announced = Option<Result<(Vec<Facts>, String), FactsRefusal>>;

pub(crate) fn announced(
    receipts: Option<Result<&CompilerReceipts, &FactsRefusal>>,
    analysis: &[VerifiedAnalysis],
    (excludes_tests, navigation): (bool, bool),
    source: &mut archkeel_source::SourceTree,
    files: &[String],
) -> Announced {
    Some(receipts?.map_err(Clone::clone).and_then(|receipts| {
        let mut scanned = BTreeMap::new();
        for file in files.iter().filter(|file| file.ends_with(".rs")) {
            // A failed read can leave an earlier digest in the source tree.
            let digest = source
                .read(file)
                .and_then(|_| source.input_digest(file))
                .map(str::to_owned);
            scanned.insert(file.clone(), digest);
        }
        read_receipts(receipts, analysis, &scanned, excludes_tests, navigation)
    }))
}

fn read_receipts(
    receipts: &CompilerReceipts,
    verified_analysis: &[VerifiedAnalysis],
    scanned: &Scanned,
    excludes_tests: bool,
    navigation: bool,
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
            navigation,
        };
        checked.insert(run.config.cfg_name());
        let mut facts = want.read(scanned, UnitFiles::Check(&run.dir))?;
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
            checked.contains(&Config::Default.cfg_name())
                && (navigation
                    || archkeel_facts::type_reach::matrix()
                        .iter()
                        .all(|config| checked.contains(&config.cfg_name()))),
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
    scanned: &Scanned,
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
    let (_, files) = matching.next()?;
    if matching.next().is_some() || files.len() != units.len() {
        return None;
    }
    if !files
        .values()
        .all(|text| inventory_written(text) == Some(true))
    {
        return None;
    }
    let facts = expected.read(scanned, UnitFiles::Loaded(files)).ok()?;
    let written = facts.written;
    written.has_modules().then_some(written)
}

#[cfg(test)]
#[path = "../tests/unit/type_reach_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/type_reach_real_tests.rs"]
mod real_tests;
