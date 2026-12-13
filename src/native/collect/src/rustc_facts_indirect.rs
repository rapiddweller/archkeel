// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Collect the compiler analysis receipt of Rust indirect call sites (AD-2260, AD-3415).

use crate::rustc_facts_analysis_cache as analysis_cache;
use crate::rustc_facts_cache as cache;
use crate::rustc_facts_command::sealed;
use crate::rustc_facts_job::Job;
use crate::rustc_facts_members::{configs, flags, set_driver_vars};
use crate::rustc_facts_records::{check_header, load, ReceiptIdentity};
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
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::time::Instant;

struct PassCtx<'a> {
    manifests_sha: &'a str,
    verification: &'a mut analysis_cache::VerificationCache,
}

pub(super) fn build(
    job: &Job<'_>,
    wants_written: bool,
    manifests_sha: &str,
    verification: &mut analysis_cache::VerificationCache,
) -> AnalysisReceipts {
    let start = Instant::now();
    // The window inventory reads the same configurations as the written facts (AD-2260, rule 12).
    // More features than the cap give no configurations, and the receipt is then incomplete.
    let matrix = configs(job.members);
    let complete = matrix.is_ok();
    let mut ctx = PassCtx {
        manifests_sha,
        verification,
    };
    let runs = matrix
        .into_iter()
        .flatten()
        .map(|config| {
            let (dir, units, complete) =
                build_receipt(job, &config, wants_written, false, &mut ctx).unwrap_or_default();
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
    ctx: &mut PassCtx<'_>,
) -> Option<(PathBuf, Vec<String>, bool)> {
    let base = job.work.join("indirect-analysis").join(config.dir_name());
    let raw = base.join("raw");
    let published = job.published.join("indirect").join(config.dir_name());
    let cfg = config.cfg_name();
    // Valid receipts that cover the request stay: publish the verified bytes directly without
    // deleting `.index` or re-running `cargo check --release`.
    if !force {
        if let Some(hit) = analysis_cache::valid(
            &raw,
            job,
            &cfg,
            wants_written,
            ctx.manifests_sha,
            ctx.verification,
        ) {
            analysis_cache::publish_verified(&published, &hit.units, &hit.files)?;
            std::fs::write(published.with_extension("index"), &hit.index_bytes).ok()?;
            // Truncate any prior run's `cargo.log` so diagnostics reflect zero Cargo starts on hit.
            let _ = std::fs::write(base.join("cargo.log"), b"");
            return Some((published, hit.units, true));
        }
    }
    analysis_cache::remove_index(&raw)?;
    // Even a failed Cargo invocation can change inputs.
    ctx.verification.clear_sources();
    let output = run_release_check(job, config, &base, &raw, wants_written)?;
    let (units, matched) = units(&raw, job, std::str::from_utf8(&output.stdout).ok()?)?;
    if output.status.success() && !matched && !force {
        eprintln!("rustc facts: {cfg} has missing or incomplete receipts; analyzing again");
        return build_receipt(job, config, wants_written, true, ctx);
    }
    if !(output.status.success() && matched) {
        analysis_cache::publish(&raw, &published, &units)?;
        return Some((published, units, false));
    }
    let Some(scanned) =
        analysis_cache::receipt_hashes_with_bytes(&raw, job, &cfg, ctx.verification)
    else {
        eprintln!("rustc facts: {cfg} receipt validation failed");
        return (!force)
            .then(|| build_receipt(job, config, wants_written, true, ctx))
            .flatten();
    };
    if analysis_cache::publish_and_seal(
        &raw,
        &published,
        &units,
        job,
        &scanned.held,
        &scanned.files,
        ctx.manifests_sha,
    )
    .is_none()
    {
        eprintln!("rustc facts: {cfg} receipt seal failed");
        return None;
    }
    Some((published, units, true))
}

fn run_release_check(
    job: &Job<'_>,
    config: &Config,
    base: &Path,
    raw: &Path,
    wants_written: bool,
) -> Option<std::process::Output> {
    // Share one Cargo target across Pass 1 (debug) and Pass 2 (release) configs so external
    // third-party crates compile once instead of per configuration.
    let target = job.work.join("target");
    let manifest_dir = job.manifest.parent().unwrap_or(job.manifest);
    let cargo = |subcommand| {
        let mut cmd = sealed(job.rustup, job.channel, subcommand);
        cmd.args(["--workspace", "--release", "--locked", "--manifest-path"])
            .arg(job.manifest)
            .current_dir(manifest_dir);
        cmd
    };
    if !cache::clean_workspace(&target, cargo("clean")).ok()? {
        return None;
    }
    if raw.try_exists().ok()? {
        std::fs::remove_dir_all(raw).ok()?;
    }
    std::fs::create_dir_all(raw).ok()?;
    let log = base.join("cargo.log");
    let mut cmd = cargo("check");
    cmd.arg("--message-format=json")
        .args(flags(config))
        .env("CARGO_TARGET_DIR", &target)
        .env("RUSTC_WORKSPACE_WRAPPER", job.driver)
        .stderr(std::fs::File::create(&log).ok()?);
    set_driver_vars(
        &mut cmd,
        base,
        job.members,
        &job.analysis_vars(config, raw, wants_written),
    )?;
    crate::progress::output(&mut cmd, Some(&log)).ok()
}

/// Cargo reports target roots even when the final artifact name has no metadata suffix.
fn cargo_targets(job: &Job<'_>, stdout: &str) -> Option<BTreeMap<(String, String), usize>> {
    let mut expected = BTreeMap::new();
    for line in stdout.lines() {
        let row: Value = serde_json::from_str(line).ok()?;
        let manifests = &job.members.manifests;
        if row.get("reason")?.as_str()? != "compiler-artifact"
            || !manifests.contains(row.get("manifest_path")?.as_str()?)
        {
            continue;
        }
        *expected.entry(cargo_target(&row, job.root)?).or_default() += 1;
    }
    Some(expected)
}

pub(super) fn cargo_target(artifact: &Value, root: &str) -> Option<(String, String)> {
    let target = artifact.get("target")?;
    let path = Path::new(target.get("src_path")?.as_str()?)
        .canonicalize()
        .ok()?;
    let source = path.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
    let name = target.get("name")?.as_str()?.replace('-', "_");
    Some((name, source))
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

pub(super) fn unit_target(path: &Path) -> Option<(String, String)> {
    // Only the header line carries `crate` and `artifact_sources`; avoid reading the full receipt.
    let mut first = String::new();
    std::io::BufReader::new(std::fs::File::open(path).ok()?)
        .read_line(&mut first)
        .ok()?;
    let build: Value = serde_json::from_str(&first).ok()?;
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
    let Some(receipts) = receipts else {
        return Default::default();
    };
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
    let mut verification = analysis_cache::VerificationCache::default();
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
                || !unit
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                || !names.insert((name.clone(), unit))
            {
                complete = false;
                continue;
            }
            let Some((files, observed, finished)) =
                snapshot.and_then(|item| item.1.get(unit)).and_then(|text| {
                    read_unit(
                        text,
                        (unit, &name),
                        receipts,
                        &inputs,
                        root,
                        &mut verification,
                    )
                })
            else {
                complete = false;
                continue;
            };
            digests.extend(files);
            if config_valid && *run_complete && finished {
                configured
                    .entry(analysis_name.clone())
                    .or_default()
                    .extend(observed.keys().cloned());
            }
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
    verification: &mut analysis_cache::VerificationCache,
) -> Option<UnitObservation> {
    let (header, rows, decoded) = load(text)?;
    check_header(
        &header,
        identity,
        ReceiptIdentity {
            rustc: &receipts.rustc,
            target: &receipts.target_triple,
            driver: &receipts.driver_sha256,
            lock: &receipts.cargo_lock_sha256,
        },
    )?;
    let files = verification.matching_sources(&header, root)?;
    if files.iter().any(|(path, digest)| {
        inputs
            .get(path.as_str())
            .is_some_and(|observed| *observed != digest)
    }) {
        return None;
    }
    let mut observed = BTreeMap::new();
    let finished = observe(&rows, &mut observed);
    Some((files, observed, decoded && finished))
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
            // Written rows belong to the written reader. A row kind that no reader knows keeps the unit incomplete.
            "door_bindings" | "door_site" | "door_unlocated" | "signature_type" => continue,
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

#[cfg(test)]
#[path = "rustc_facts_indirect_tests.rs"]
mod tests;
