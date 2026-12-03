// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Collect a separate production receipt for Rust indirect call sites (AD-2260).

use crate::rustc_facts_command::{sealed, Job};
use crate::rustc_facts_members::{configs, flags, set_driver_vars};
use crate::rustc_facts_records::load;
use archkeel_facts::data::RuntimeSite;
use archkeel_facts::envelope::Facts;
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::indirect_calls::{IndirectCall, IndirectCalls, IndirectKind, IndirectSite};
use archkeel_facts::type_reach::Config;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

pub(super) fn build(job: &Job<'_>) -> Value {
    let start = Instant::now();
    // The window inventory reads the same configurations as the written facts (AD-2260, rule 12).
    // More features than the cap give no configurations, and the receipt is then incomplete.
    let matrix = configs(job.members);
    let runs: Vec<Value> = matrix
        .iter()
        .flatten()
        .map(|config| {
            build_receipt(job, config).unwrap_or_else(
                || json!({"name": config.cfg_name(), "dir": "", "units": [], "complete": false}),
            )
        })
        .collect();
    json!({
        "configs": runs,
        "complete": matrix.is_ok(),
        "milliseconds": start.elapsed().as_millis(),
    })
}

fn build_receipt(job: &Job<'_>, config: &Config) -> Option<Value> {
    let base = job.work.join("indirect-release");
    let raw = job.published.join("indirect").join(config.dir_name());
    let target = base.join("target");
    let run = |subcommand| {
        let mut cmd = sealed(job.rustup, job.channel, subcommand);
        cmd.args(["--workspace", "--locked", "--manifest-path"])
            .arg(job.manifest)
            .current_dir(job.manifest.parent().unwrap_or(job.manifest))
            .env("CARGO_TARGET_DIR", &target);
        cmd
    };
    // Clean only the workspace members: each configuration rebuilds them and keeps the dependencies.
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
    std::fs::create_dir_all(&base).ok()?;
    std::fs::create_dir_all(&raw).ok()?;
    let log = base.join(format!("{}.log", config.dir_name()));
    let mut cmd = run("build");
    cmd.args(["--release", "--message-format=json"])
        .args(flags(config))
        .env("RUSTC_WORKSPACE_WRAPPER", job.driver)
        .stderr(std::fs::File::create(&log).ok()?);
    set_driver_vars(
        &mut cmd,
        &base,
        job.members,
        &[
            ("AK_FACTS_DIR", raw.display().to_string()),
            ("AK_FACTS_CFG", config.cfg_name()),
            ("AK_FACTS_ROOT", job.root.to_owned()),
            ("AK_FACTS_DRIVER_SHA256", job.driver_sha256.to_owned()),
            ("AK_FACTS_LOCK_SHA256", job.lock_sha256.to_owned()),
            ("AK_FACTS_EXCLUDE_TEST_REGISTRATIONS", "0".to_owned()),
            ("AK_FACTS_INDIRECT_CALLS", "1".to_owned()),
        ],
    )?;
    let output = crate::progress::output(&mut cmd, Some(&log)).ok()?;
    let (units, matched) = units(&raw, job, std::str::from_utf8(&output.stdout).ok()?)?;
    let complete = output.status.success() && matched;
    Some(json!({"name": config.cfg_name(), "dir": raw, "units": units, "complete": complete}))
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

/// Bind the separate production files to the inputs that the Rust worker actually read.
pub(crate) fn read(
    descriptor: Option<&Path>,
    facts: &Facts,
) -> (IndirectCalls, BTreeMap<String, BTreeSet<IndirectSite>>) {
    let read = || {
        let text = std::fs::read_to_string(descriptor?).ok()?;
        let descriptor = serde_json::from_str(&text).ok()?;
        verified(&descriptor, facts)
    };
    read().unwrap_or_default()
}

fn verified(
    descriptor: &Value,
    facts: &Facts,
) -> Option<(IndirectCalls, BTreeMap<String, BTreeSet<IndirectSite>>)> {
    let inventory = descriptor.get("indirect")?;
    let runs = inventory.get("configs")?.as_array()?;
    let mut complete = inventory.get("complete")?.as_bool()? && !runs.is_empty();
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
    for run in runs {
        let name = run.get("name")?.as_str()?;
        let config_valid = Config::named(name).is_some() && configurations.insert(name);
        complete &= config_valid;
        let run_complete = run.get("complete")?.as_bool()?;
        complete &= run_complete;
        let dir = Path::new(run.get("dir")?.as_str()?);
        let units = run.get("units")?.as_array()?;
        complete &= !units.is_empty();
        for unit in units {
            let Some(unit) = unit.as_str().filter(|unit| {
                !unit.is_empty() && unit.bytes().all(unit_byte) && names.insert((name, *unit))
            }) else {
                complete = false;
                continue;
            };
            let Some((files, observed, finished)) =
                read_unit(dir, (unit, name), descriptor, &inputs)
            else {
                complete = false;
                continue;
            };
            digests.extend(files);
            record_configured(
                &mut configured,
                name,
                &observed,
                config_valid && run_complete && finished,
            );
            for (site, seen) in observed {
                let entry = sites.entry(site).or_default();
                entry.kinds.extend(seen.kinds);
                entry.expressions.extend(seen.expressions);
            }
            complete &= finished;
        }
    }
    complete &= !names.is_empty();
    let mut rows = Vec::new();
    let mut external_sites = 0;
    for (site, seen) in sites {
        // A library call can be inlined, but a handover must bind to a project source file.
        if !digests.contains_key(&site.file) {
            complete &= !seen.kinds.contains(&IndirectKind::CallbackHandover);
            external_sites += 1;
            continue;
        }
        let own = inputs.contains_key(site.owner_file.as_str());
        let row = call_row(site, seen, own, facts, &digests, descriptor);
        complete &= row.runtime_site.is_some();
        rows.push(row);
    }
    Some((
        IndirectCalls {
            complete,
            sites: rows,
            external_sites,
            milliseconds: Some(inventory.get("milliseconds")?.as_u64()?),
        },
        configured,
    ))
}

fn call_row(
    site: IndirectSite,
    seen: ObservedSite,
    own: bool,
    facts: &Facts,
    digests: &BTreeMap<String, String>,
    descriptor: &Value,
) -> IndirectCall {
    let ObservedSite { kinds, expressions } = seen;
    let mut owners = facts
        .files
        .iter()
        .filter(|file| file.rel_path == site.owner_file);
    let module = match (own, owners.next(), owners.next()) {
        (true, Some(owner), None) => Some(owner.module.as_str().to_owned()),
        _ => None,
    };
    let witness = (|| {
        let material = serde_json::to_vec(&(
            &site,
            &kinds,
            digests.get(&site.owner_file)?,
            digests.get(&site.file)?,
            descriptor.get("rustc")?,
            descriptor.get("cargo_lock_sha256")?,
        ))
        .ok()?;
        Some(sha256_hex(&material))
    })();
    let runtime_site = (|| {
        let (Some(Some(expression)), None) = (expressions.first(), expressions.iter().nth(1))
        else {
            return None;
        };
        witness.as_ref()?;
        module.as_ref()?;
        let position = serde_json::to_string(&site).ok()?;
        let kinds = serde_json::to_string(&kinds).ok()?;
        RuntimeSite::exact(
            &site.file,
            &site.caller,
            &position,
            &format!("{kinds}\0{expression}"),
        )
    })();
    IndirectCall {
        site,
        kinds,
        module,
        witness,
        runtime_site,
    }
}

#[derive(Default)]
struct ObservedSite {
    kinds: BTreeSet<IndirectKind>,
    expressions: BTreeSet<Option<String>>,
}

type UnitObservation = (
    Vec<(String, String)>,
    BTreeMap<IndirectSite, ObservedSite>,
    bool,
);

fn read_unit(
    dir: &Path,
    identity: (&str, &str),
    descriptor: &Value,
    inputs: &BTreeMap<&str, &str>,
) -> Option<UnitObservation> {
    let text = std::fs::read_to_string(dir.join(format!("{}.jsonl", identity.0))).ok()?;
    let (header, rows) = load(&text)?;
    let files = check_header(&header, identity, descriptor, inputs)?;
    let mut observed = BTreeMap::new();
    let finished = observe(&rows, &mut observed)?;
    Some((files, observed, finished))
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

fn check_header(
    header: &str,
    (unit, config): (&str, &str),
    descriptor: &Value,
    inputs: &BTreeMap<&str, &str>,
) -> Option<Vec<(String, String)>> {
    let build: Value = serde_json::from_str(header).ok()?;
    if build.get("k")?.as_str()? != "build"
        || build.get("schema")?.as_u64()? != 1
        || build.get("unit")?.as_str()? != unit
        || build.get("test")?.as_bool()?
        || build.get("cfg")?.as_str()? != config
    {
        return None;
    }
    for key in [
        "rustc",
        "target_triple",
        "driver_sha256",
        "cargo_lock_sha256",
    ] {
        if build.get(key)?.as_str()?.trim() != descriptor.get(key)?.as_str()?.trim() {
            return None;
        }
    }
    let files = build.get("files")?.as_array()?;
    files
        .iter()
        .map(|file| {
            let [path, digest] = file.as_array()?.as_slice() else {
                return None;
            };
            let (path, digest) = (path.as_str()?, digest.as_str()?);
            if inputs.get(path).is_some_and(|observed| *observed != digest) {
                return None;
            }
            Some((path.to_owned(), digest.to_owned()))
        })
        .collect()
}

fn observe(rows: &[String], sites: &mut BTreeMap<IndirectSite, ObservedSite>) -> Option<bool> {
    let (inventory, calls) = rows.split_first()?;
    let inventory: Value = serde_json::from_str(inventory).ok()?;
    if inventory.get("k")?.as_str()? != "indirect_inventory" {
        return None;
    }
    for call in calls {
        let row: Value = serde_json::from_str(call).ok()?;
        match row.get("k")?.as_str()? {
            "door_bindings" | "door_site" | "door_unlocated" => continue,
            "indirect_call" => {}
            _ => return None,
        }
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
        let expression = name("expression");
        let site = sites.entry(site).or_default();
        site.kinds.insert(kind);
        site.expressions.insert(expression);
    }
    inventory.get("complete")?.as_bool()
}
