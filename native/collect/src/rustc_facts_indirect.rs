// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Collect the compiler analysis receipt of Rust indirect call sites (AD-2260, AD-3415).

use crate::rustc_facts_analysis_cache as analysis_cache;
use crate::rustc_facts_command::sealed;
use crate::rustc_facts_job::Job;
use crate::rustc_facts_members::{configs, flags, set_driver_vars};
use crate::rustc_facts_records::{check_header, load, sources_match, ReceiptIdentity};
use archkeel_facts::data::{OperationAnchor, RuntimeSite};
use archkeel_facts::envelope::Facts;
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::indirect_calls::{
    CompilerOperation, CompilerProvenance, IndirectCall, IndirectCalls, IndirectKind, IndirectSite,
};
use archkeel_facts::type_reach::{
    AnalysisReceipts, AnalysisRun, CompilerReceipts, CompilerRun, Config,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub(super) fn build(job: &Job<'_>, wants_written: bool) -> AnalysisReceipts {
    let start = Instant::now();
    // The window inventory reads the same configurations as the written facts (AD-2260, rule 12).
    // More features than the cap give no configurations, and the receipt is then incomplete.
    let matrix = configs(job.members);
    let complete = matrix.is_ok();
    let runs = matrix
        .into_iter()
        .flatten()
        .map(|config| {
            let (dir, units, complete) =
                build_receipt(job, &config, wants_written, false).unwrap_or_default();
            AnalysisRun {
                run: CompilerRun { config, dir, units },
                complete,
            }
        })
        .collect();
    AnalysisReceipts {
        runs,
        complete,
        milliseconds: u64::try_from(start.elapsed().as_millis()).ok(),
    }
}

fn build_receipt(
    job: &Job<'_>,
    config: &Config,
    wants_written: bool,
    force: bool,
) -> Option<(PathBuf, Vec<String>, bool)> {
    let base = job.work.join("indirect-analysis").join(config.dir_name());
    let raw = base.join("raw");
    let published = job.published.join("indirect").join(config.dir_name());
    let target = base.join("target");
    let run = |subcommand| {
        let mut cmd = sealed(job.rustup, job.channel, subcommand);
        cmd.args(["--workspace", "--locked", "--manifest-path"])
            .arg(job.manifest)
            .current_dir(job.manifest.parent().unwrap_or(job.manifest))
            .env("CARGO_TARGET_DIR", &target);
        cmd
    };
    // Valid receipts that cover the request stay: a request for fewer facts than they hold is met by
    // them. The run then keeps their written property, so the index still describes the files.
    let held_written = (!force)
        .then(|| analysis_cache::valid(&raw, job, &config.cfg_name(), wants_written))
        .flatten();
    let hit = held_written.is_some();
    let keep_written = held_written.unwrap_or(wants_written);
    match std::fs::remove_file(raw.with_extension("index")) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    if !hit {
        if target.is_dir()
            && !run("clean")
                .arg("--release")
                .output()
                .ok()?
                .status
                .success()
        {
            return None;
        }
        if raw.try_exists().ok()? {
            std::fs::remove_dir_all(&raw).ok()?;
        }
    }
    std::fs::create_dir_all(&base).ok()?;
    std::fs::create_dir_all(&raw).ok()?;
    let log = base.join("cargo.log");
    let mut cmd = run("check");
    cmd.args(["--release", "--message-format=json"])
        .args(flags(config))
        .env("RUSTC_WORKSPACE_WRAPPER", job.driver)
        .stderr(std::fs::File::create(&log).ok()?);
    set_driver_vars(
        &mut cmd,
        &base,
        job.members,
        &driver_vars(job, config, &raw, keep_written),
    )?;
    let output = crate::progress::output(&mut cmd, Some(&log)).ok()?;
    let (units, matched) = units(&raw, job, std::str::from_utf8(&output.stdout).ok()?)?;
    if output.status.success() && !matched && !force {
        eprintln!(
            "rustc facts: {} has missing or incomplete receipts; analyzing again",
            config.cfg_name()
        );
        return build_receipt(job, config, wants_written, true);
    }
    let complete = output.status.success() && matched;
    let sealed = complete
        .then(|| analysis_cache::receipt_hashes(&raw, job, &config.cfg_name()))
        .flatten();
    if sealed.is_none() && (hit || complete) {
        eprintln!(
            "rustc facts: {} receipt validation failed",
            config.cfg_name()
        );
        return if force {
            None
        } else {
            build_receipt(job, config, wants_written, true)
        };
    }
    analysis_cache::publish(
        &raw,
        &published,
        &units,
        sealed.as_ref().map(|held| &held.hashes),
    )?;
    if let Some(held) = &sealed {
        if analysis_cache::seal(&raw, job, &config.cfg_name(), held).is_none() {
            eprintln!("rustc facts: {} receipt seal failed", config.cfg_name());
            return None;
        }
        if std::fs::copy(
            raw.with_extension("index"),
            published.with_extension("index"),
        )
        .is_err()
        {
            let _ = std::fs::remove_file(raw.with_extension("index"));
            return None;
        }
    }
    Some((published, units, complete))
}

/// The variables that tell the driver where to write and what the analysis pass records.
fn driver_vars(
    job: &Job<'_>,
    config: &Config,
    raw: &Path,
    keep_written: bool,
) -> Vec<(&'static str, String)> {
    vec![
        ("AK_FACTS_DIR", raw.display().to_string()),
        ("AK_FACTS_CFG", config.cfg_name()),
        ("AK_FACTS_ROOT", job.root.to_owned()),
        ("AK_FACTS_DRIVER_SHA256", job.driver_sha256.to_owned()),
        ("AK_FACTS_LOCK_SHA256", job.lock_sha256.to_owned()),
        ("AK_FACTS_EXCLUDE_TEST_REGISTRATIONS", "0".to_owned()),
        ("AK_FACTS_INDIRECT_CALLS", "1".to_owned()),
        (
            "AK_FACTS_ANALYSIS_WRITTEN",
            u8::from(keep_written).to_string(),
        ),
    ]
}

/// Cargo reports target roots even when the final artifact name has no metadata suffix.
fn cargo_targets(job: &Job<'_>, stdout: &str) -> Option<BTreeMap<(String, String), usize>> {
    let mut expected = BTreeMap::new();
    for line in stdout.lines() {
        let row: Value = serde_json::from_str(line).ok()?;
        if row.get("reason")?.as_str()? != "compiler-artifact" {
            continue;
        }
        let manifest = row.get("manifest_path")?.as_str()?;
        if !job.members.manifests.contains(manifest) {
            continue;
        }
        let path = Path::new(row.pointer("/target/src_path")?.as_str()?)
            .canonicalize()
            .ok()?;
        let root = path
            .strip_prefix(job.root)
            .ok()?
            .to_str()?
            .replace('\\', "/");
        let name = row.pointer("/target/name")?.as_str()?.replace('-', "_");
        *expected.entry((name, root)).or_insert(0usize) += 1;
    }
    Some(expected)
}

fn units(raw: &Path, job: &Job<'_>, stdout: &str) -> Option<(Vec<String>, bool)> {
    let mut found = BTreeMap::new();
    let mut names = Vec::new();
    let mut complete = true;
    for file in std::fs::read_dir(raw).ok()? {
        let path = file.ok()?.path();
        if path.extension()?.to_str()? != "jsonl" {
            complete = false;
            continue;
        }
        names.push(path.file_stem()?.to_str()?.to_owned());
        if let Some(target) = unit_target(&path) {
            *found.entry(target).or_insert(0usize) += 1;
        } else {
            complete = false;
        }
    }
    names.sort_unstable();
    complete &=
        !names.is_empty() && cargo_targets(job, stdout).is_some_and(|expected| found == expected);
    Some((names, complete))
}

fn unit_target(path: &Path) -> Option<(String, String)> {
    let source = std::fs::read_to_string(path).ok()?;
    let build: Value = serde_json::from_str(source.lines().next()?).ok()?;
    let name = build.get("crate")?.as_str()?.to_owned();
    let root = build.pointer("/artifact_sources/0")?.as_str()?.to_owned();
    Some((name, root))
}

/// Bind the separate production files to the inputs that the Rust collector actually read.
pub(crate) fn read(
    receipts: Option<&CompilerReceipts>,
    facts: &Facts,
    root: &Path,
    verified_analysis: &[(Config, BTreeMap<String, String>)],
) -> (IndirectCalls, BTreeMap<String, BTreeSet<IndirectSite>>) {
    receipts
        .map(|receipts| verified(receipts, facts, root, verified_analysis))
        .unwrap_or_default()
}

fn verified(
    receipts: &CompilerReceipts,
    facts: &Facts,
    root: &Path,
    verified_analysis: &[(Config, BTreeMap<String, String>)],
) -> (IndirectCalls, BTreeMap<String, BTreeSet<IndirectSite>>) {
    let inventory = &receipts.analysis;
    let mut complete = inventory.complete && !inventory.runs.is_empty();
    let mut sites = BTreeMap::<_, ObservedSite>::new();
    let mut configured = BTreeMap::<String, BTreeSet<IndirectSite>>::new();
    let mut digests = BTreeMap::new();
    let inputs: BTreeMap<_, _> = facts
        .inputs
        .iter()
        .map(|input| (input.path.as_str(), input.digest.as_str()))
        .collect();
    let mut names = BTreeSet::new();
    let mut configurations = BTreeSet::new();
    for AnalysisRun {
        run,
        complete: run_complete,
    } in &inventory.runs
    {
        let name = run.config.cfg_name();
        let analysis_name = run.config.analysis_name();
        let config_valid = configurations.insert(name.clone());
        complete &= config_valid;
        complete &= *run_complete && !run.units.is_empty();
        let snapshot = verified_analysis.iter().find(|item| item.0 == run.config);
        for unit in &run.units {
            if unit.is_empty()
                || !unit.bytes().all(unit_byte)
                || !names.insert((name.clone(), unit))
            {
                complete = false;
                continue;
            }
            let Some((files, observed, finished)) = snapshot
                .and_then(|item| item.1.get(unit))
                .and_then(|text| read_unit(text, (unit, &name), receipts, &inputs, root))
            else {
                complete = false;
                continue;
            };
            digests.extend(files);
            record_configured(
                &mut configured,
                &analysis_name,
                &observed,
                config_valid && *run_complete && finished,
            );
            for (site, seen) in observed {
                let entry = sites.entry(site).or_default();
                entry.kinds.extend(seen.kinds);
                entry.source.extend(seen.source);
                entry.operations.extend(seen.operations);
            }
            complete &= finished;
        }
    }
    complete &= !names.is_empty() && !digests.is_empty();
    let mut rows = Vec::new();
    for (site, seen) in sites {
        // A library call can be inlined, but a handover must bind to a project source file.
        if !digests.contains_key(&site.file) {
            complete &= !seen.kinds.contains(&IndirectKind::CallbackHandover);
            continue;
        }
        let own = inputs.contains_key(site.owner_file.as_str());
        let row = call_row(site, seen, own, facts);
        complete &= row.runtime_site.is_some();
        rows.push(row);
    }
    (
        IndirectCalls {
            provenance: (!digests.is_empty()).then(|| CompilerProvenance {
                rustc: receipts.rustc.clone(),
                target_triple: receipts.target_triple.clone(),
                driver_sha256: receipts.driver_sha256.clone(),
                cargo_lock_sha256: receipts.cargo_lock_sha256.clone(),
            }),
            complete,
            sites: rows,
            milliseconds: inventory.milliseconds,
        },
        configured,
    )
}

fn call_row(site: IndirectSite, seen: ObservedSite, own: bool, facts: &Facts) -> IndirectCall {
    let ObservedSite {
        kinds,
        source,
        operations,
    } = seen;
    let mut owners = facts
        .files
        .iter()
        .filter(|file| file.rel_path == site.owner_file);
    let module = match (own, owners.next(), owners.next()) {
        (true, Some(owner), None) => Some(owner.module.as_str().to_owned()),
        _ => None,
    };
    let text = source
        .first()
        .filter(|_| source.len() == 1)
        .and_then(Option::as_ref);
    let witness = (|| {
        let (item, expression) = text?;
        if operations.contains(&None) {
            return None;
        }
        let material =
            serde_json::to_vec(&(item, expression, &operations, &site.owner_file)).ok()?;
        Some(sha256_hex(&material))
    })();
    let runtime_site = (|| {
        let (item, expression) = text?;
        let anchor = OperationAnchor::of(item, expression)?;
        let compiler = witness.as_ref()?;
        RuntimeSite::exact(&site.file, &site.caller, anchor, compiler)
    })();
    IndirectCall {
        site,
        kinds,
        operations: operations.into_iter().flatten().collect(),
        module,
        witness,
        runtime_site,
    }
}

#[derive(Default)]
struct ObservedSite {
    kinds: BTreeSet<IndirectKind>,
    source: BTreeSet<Option<(String, String)>>,
    operations: BTreeSet<Option<CompilerOperation>>,
}

type UnitObservation = (
    Vec<(String, String)>,
    BTreeMap<IndirectSite, ObservedSite>,
    bool,
);

fn read_unit(
    text: &str,
    identity: (&str, &str),
    receipts: &CompilerReceipts,
    inputs: &BTreeMap<&str, &str>,
    root: &Path,
) -> Option<UnitObservation> {
    let (header, rows, decoded) = load(text)?;
    let files = check_header(
        &header,
        identity,
        ReceiptIdentity {
            rustc: &receipts.rustc,
            target: &receipts.target_triple,
            driver: &receipts.driver_sha256,
            lock: &receipts.cargo_lock_sha256,
        },
        inputs,
    )?;
    if !sources_match(&header, root) {
        return None;
    }
    let mut observed = BTreeMap::new();
    let finished = observe(&rows, &mut observed);
    Some((files, observed, decoded && finished))
}

fn record_configured(
    configured: &mut BTreeMap<String, BTreeSet<IndirectSite>>,
    name: &str,
    observed: &BTreeMap<IndirectSite, ObservedSite>,
    verified: bool,
) {
    if verified {
        configured
            .entry(name.to_owned())
            .or_default()
            .extend(observed.keys().cloned());
    }
}

fn unit_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')
}

fn observe(rows: &[Value], sites: &mut BTreeMap<IndirectSite, ObservedSite>) -> bool {
    let (complete, calls) = match rows.split_first() {
        Some((inventory, calls)) if inventory["k"] == "indirect_inventory" => (
            inventory.get("complete").and_then(Value::as_bool) == Some(true),
            calls,
        ),
        _ => (false, rows),
    };
    let mut complete = complete;
    for call in calls {
        match call.get("k").and_then(Value::as_str).unwrap_or_default() {
            "door_bindings" | "door_site" | "door_unlocated" => continue,
            "indirect_call" => complete &= observe_call(call, sites).is_some(),
            _ => complete = false,
        }
    }
    complete
}

fn observe_call(row: &Value, sites: &mut BTreeMap<IndirectSite, ObservedSite>) -> Option<()> {
    let name = |field| {
        row.get(field)?
            .as_str()
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
    };
    let number = |field| row.get(field)?.as_u64();
    let site = IndirectSite {
        caller: name("module")?,
        owner_file: name("owner_file")?,
        file: name("file")?,
        line: number("line")?,
        col: number("col")?,
        end_line: number("end_line")?,
        end_col: number("end_col")?,
    };
    if site.line == 0 || (site.line, site.col) > (site.end_line, site.end_col) {
        return None;
    }
    let kind = serde_json::from_value(row.get("kind")?.clone()).ok()?;
    let operation = (|| {
        Some(match kind {
            IndirectKind::Virtual => CompilerOperation::Virtual {
                receiver: name("receiver")?,
                method: name("method")?,
                signature: name("signature")?,
            },
            IndirectKind::FnPointer => CompilerOperation::FnPointer {
                signature: name("signature")?,
            },
            IndirectKind::CallbackHandover => {
                let arguments: Vec<(usize, String)> =
                    serde_json::from_value(row.get("callbacks")?.clone()).ok()?;
                if arguments.is_empty() || arguments.iter().any(|(_, ty)| ty.is_empty()) {
                    return None;
                }
                CompilerOperation::CallbackHandover { arguments }
            }
        })
    })();
    let source = (|| Some((name("item")?, name("expression")?)))();
    let site = sites.entry(site).or_default();
    site.kinds.insert(kind);
    site.source.insert(source);
    site.operations.insert(operation);
    Some(())
}
