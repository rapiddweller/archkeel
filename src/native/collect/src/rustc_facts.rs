// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Build the compiler receipts for each Cargo configuration.
//!
//! It checks the pinned toolchain and `rustc-dev`, builds the rustc driver in a cache directory, and
//! runs `cargo check --all-targets` of the scanned workspace with the driver as
//! `RUSTC_WORKSPACE_WRAPPER`, once for each configuration of the matrix. Each unit writes one facts
//! file. The producer installs nothing and has no fallback: a failure is one typed cause, and the
//! reader keeps every gap of the syntax scan. `archkeel_rust_collector::type_reach` verifies the facts.
//!
//! Cargo skips a fresh unit, and the driver does not run for it. So the target and raw directories of a
//! configuration persist together. The descriptor lists only the units that Cargo reported.

use archkeel_facts::identity::sha256_hex;
use archkeel_facts::type_reach::{CompilerReceipts, CompilerRun, Config, Unavailable};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::rustc_facts_analysis_cache as analysis_cache;
use crate::rustc_facts_cache as cache;
use crate::rustc_facts_command::{sealed, WorkspaceMetadata};
use crate::rustc_facts_job::Job;
use crate::rustc_facts_members::{configs, flags, members, set_driver_vars};

#[path = "rustc_facts_indirect.rs"]
mod indirect;
pub(super) use indirect::read as read_indirect;

/// Each file of `tools/rustc-facts` that a build needs, with its path inside that crate.
macro_rules! driver_files {
    ($($name:literal),*) => {
        [$(($name, include_str!(concat!("../../../../tools/rustc-facts/", $name)))),*]
    };
}

/// The toolchain file of the driver: its channel is the pin.
const TOOLCHAIN: &str = include_str!("../../../../tools/rustc-facts/rust-toolchain.toml");

pub(crate) const SOURCES: &[(&str, &str)] = &driver_files![
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "src/body.rs",
    "src/cfg_probe.rs",
    "src/items.rs",
    "src/json.rs",
    "src/main.rs",
    "src/names.rs",
    "src/out.rs",
    "src/resolved.rs",
    "src/state.rs",
    "src/test_registration.rs",
    "src/windows.rs",
    "src/written.rs",
    "src/written_bindings.rs",
    "src/written_cause.rs",
    "src/written_handovers.rs",
    "src/written_ops.rs",
    "src/written_origin.rs",
    "src/written_signature.rs",
    "src/written_visit.rs"
];

/// The channel in the text of a `rust-toolchain.toml`.
pub(crate) fn channel_of(toolchain: &str) -> Option<&str> {
    let line = toolchain
        .lines()
        .find(|l| l.trim_start().starts_with("channel"))?;
    line.split('"').nth(1)
}

/// The channel that the driver pins.
pub(crate) fn channel() -> Option<&'static str> {
    channel_of(TOOLCHAIN)
}

/// The SHA-256 of the names and the texts of the driver source, in a fixed order.
pub(crate) fn sha256() -> String {
    let mut all = Vec::new();
    for &(name, text) in SOURCES {
        all.extend_from_slice(format!("{name}\0{}\0", text.len()).as_bytes());
        all.extend_from_slice(text.as_bytes());
    }
    sha256_hex(&all)
}

/// The driver binary for this source and channel. It is built on first use.
pub(super) fn ensure(
    rustup: &Path,
    channel: &str,
    sha: &str,
    cache: &Path,
) -> Result<PathBuf, Unavailable> {
    let dir = cache.join(format!("{channel}-{sha}"));
    let name = format!("archkeel-rustc-facts{}", std::env::consts::EXE_SUFFIX);
    let binary = dir.join("target/release").join(&name);
    if binary.is_file() {
        return Ok(binary);
    }
    std::fs::create_dir_all(cache).map_err(Unavailable::Cache)?;
    std::fs::create_dir_all(&dir).map_err(Unavailable::Cache)?;
    let _driver = crate::facts_lock::acquire(&dir.join("work.lock")).map_err(Unavailable::Cache)?;
    if binary.is_file() {
        return Ok(binary);
    }
    let fail = |_: std::io::Error| Unavailable::DriverBuildFailed;
    for &(name, text) in SOURCES {
        let file = dir.join(name);
        std::fs::create_dir_all(file.parent().unwrap_or(&dir)).map_err(fail)?;
        std::fs::write(&file, text).map_err(fail)?;
    }
    let target = dir.join("driver-target");
    let mut command = sealed(rustup, channel, "build");
    command
        .args([
            "--release",
            "--locked",
            "--message-format=json",
            "--manifest-path",
        ])
        .arg(dir.join("Cargo.toml"))
        // `rustc_private` is unstable: this is the stated limit of the driver on a stable toolchain.
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_TARGET_DIR", &target)
        .stderr(Stdio::null());
    let built = crate::progress::output(&mut command, None);
    match built {
        Ok(output) if output.status.success() => {
            std::fs::create_dir_all(dir.join("target/release")).map_err(fail)?;
            let staged = binary.with_extension("staged");
            std::fs::copy(target.join("release").join(name), &staged).map_err(fail)?;
            std::fs::rename(staged, &binary).map_err(fail)?;
            Ok(binary)
        }
        Err(error) => Err(Unavailable::SpawnFailed {
            cause: Box::new(Unavailable::DriverBuildFailed),
            error,
        }),
        _ => Err(Unavailable::DriverBuildFailed),
    }
}

/// The programs that the producer starts. A test replaces `rustup` to simulate a missing toolchain.
pub(crate) struct FactsTools {
    pub(crate) rustup: PathBuf,
}

impl FactsTools {
    /// `rustup` from the `PATH`.
    pub(crate) fn system() -> FactsTools {
        FactsTools {
            rustup: PathBuf::from("rustup"),
        }
    }

    /// Produce the facts of the Cargo workspace at `manifest` (a `Cargo.toml`) for each configuration.
    ///
    /// `scan_root` is the root of the scan: the facts record each path relative to it. `cache` is the
    /// directory for the driver build and for the target and facts directories.
    #[cfg(test)]
    pub(crate) fn produce(
        &self,
        scan_root: &Path,
        manifest: &Path,
        cache: &Path,
    ) -> Result<CompilerReceipts, Unavailable> {
        let published = cache::receipt_dir(cache).map_err(Unavailable::Cache)?;
        let mut metadata = WorkspaceMetadata::new(&self.rustup, channel());
        let (receipts, failure) = produce_for_scan(
            self,
            scan_root,
            manifest,
            cache,
            &published,
            Some(false),
            &mut metadata,
        )?;
        match failure {
            Some(cause) => Err(cause),
            None => Ok(receipts),
        }
    }
}

fn output_of(tools: &FactsTools, args: &[&str]) -> Result<Option<String>, std::io::Error> {
    let out = Command::new(&tools.rustup).args(args).output()?;
    Ok(out
        .status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).to_string()))
}

/// The text of `rustc -vV` of the pinned toolchain, and whether it has `rustc-dev`.
pub(crate) fn toolchain(tools: &FactsTools, channel: &str) -> Result<String, Unavailable> {
    let rustc = output_of(tools, &["run", channel, "rustc", "-vV"])
        .map_err(|error| Unavailable::SpawnFailed {
            cause: Box::new(Unavailable::ToolchainMissing),
            error,
        })?
        .ok_or(Unavailable::ToolchainMissing)?;
    let installed = output_of(
        tools,
        &["component", "list", "--installed", "--toolchain", channel],
    )
    .map_err(|error| Unavailable::SpawnFailed {
        cause: Box::new(Unavailable::RustcDevMissing),
        error,
    })?;
    let has_dev = installed.is_some_and(|list| list.lines().any(|l| l.starts_with("rustc-dev")));
    if has_dev {
        Ok(rustc)
    } else {
        Err(Unavailable::RustcDevMissing)
    }
}

/// The units of the workspace that `cargo check` reported, fresh ones too. The name of a unit is the
/// crate name and the metadata hash of its `.rmeta` file, as the driver names its file, and `-test`.
pub(crate) fn units_of(stdout: &str, members: &BTreeSet<String>) -> Option<BTreeSet<String>> {
    let mut units = BTreeSet::new();
    for message in stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        let text =
            |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        let member = text(&message, "manifest_path").is_some_and(|m| members.contains(&m));
        if text(&message, "reason").as_deref() != Some("compiler-artifact") || !member {
            continue;
        }
        let kinds = message.pointer("/target/kind").and_then(Value::as_array);
        let script = kinds.is_some_and(|k| k.iter().any(|kind| kind == "custom-build"));
        if script {
            units.insert(build_script_unit(&message)?);
            continue;
        }
        let rmeta = message
            .get("filenames")
            .and_then(Value::as_array)
            .and_then(|all| {
                all.iter()
                    .filter_map(Value::as_str)
                    .find(|f| f.ends_with(".rmeta"))
                    .map(str::to_string)
            });
        let stem = rmeta.and_then(|f| {
            Path::new(&f)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
        });
        let test = message.pointer("/profile/test") == Some(&Value::Bool(true));
        units.extend(stem.map(|s| {
            format!(
                "{}{}",
                s.trim_start_matches("lib"),
                if test { "-test" } else { "" }
            )
        }));
    }
    Some(units)
}

fn build_script_unit(artifact: &Value) -> Option<String> {
    let name = artifact
        .pointer("/target/name")?
        .as_str()?
        .replace('-', "_");
    // Cargo exposes the executable alias and puts rustc's extra filename hash in its directory.
    let output = Path::new(artifact.get("filenames")?.as_array()?.first()?.as_str()?);
    let (_, hash) = output.parent()?.file_name()?.to_str()?.rsplit_once('-')?;
    Some(format!("{name}-{hash}"))
}

/// Run `cargo check` for one configuration against the shared workspace `CARGO_TARGET_DIR`:
/// returns the units that it reported, or `None` when it fails.
fn run_check(
    job: &Job<'_>,
    config: &Config,
    raw: &Path,
    force_clean: bool,
    source_cache: &mut analysis_cache::SourceDigestCache,
) -> Result<Option<BTreeSet<String>>, std::io::Error> {
    let Some(base) = raw.parent() else {
        return Ok(None);
    };
    if analysis_cache::remove_index(raw).is_none() {
        return Ok(None);
    }
    let target = job.work.join("target");
    let cargo = |subcommand| {
        let mut cmd = sealed(job.rustup, job.channel, subcommand);
        cmd.args(["--workspace", "--locked", "--manifest-path"])
            .arg(job.manifest)
            .current_dir(job.manifest.parent().unwrap_or(job.manifest));
        cmd
    };
    let mut clean = cargo("clean");
    clean.args(["--profile", "dev"]);
    if !cache::clean_workspace(&target, clean)? {
        return Ok(None);
    }
    if raw.try_exists()? {
        std::fs::remove_dir_all(raw)?;
    }
    if std::fs::create_dir_all(raw).is_err() {
        return Ok(None);
    }
    let log_path = base.join("cargo.log");
    let Ok(log) = std::fs::File::create(&log_path) else {
        return Ok(None);
    };
    let mut cmd = cargo("check");
    cmd.args(["--all-targets", "--message-format=json"])
        .args(flags(config))
        .env("CARGO_TARGET_DIR", &target)
        .env("RUSTC_WORKSPACE_WRAPPER", job.driver)
        .stderr(log);
    let base_vars = [
        ("AK_FACTS_DIR", raw.display().to_string()),
        ("AK_FACTS_CFG", config.cfg_name()),
        ("AK_FACTS_ROOT", job.root.to_string()),
        ("AK_FACTS_DRIVER_SHA256", job.driver_sha256.to_string()),
        ("AK_FACTS_LOCK_SHA256", job.lock_sha256.to_string()),
        (
            "AK_FACTS_EXCLUDE_TEST_REGISTRATIONS",
            u8::from(job.excludes_tests).to_string(),
        ),
    ];
    if set_driver_vars(&mut cmd, base, job.members, &base_vars).is_none() {
        return Ok(None);
    }
    let output = crate::progress::output(&mut cmd, Some(&log_path))?;
    // Cargo ran: discard pre-check source digests so later configs or Pass 2 read live disk bytes.
    source_cache.clear();
    let text = String::from_utf8_lossy(&output.stdout);
    let units = output
        .status
        .success()
        .then(|| units_of(&text, &job.members.manifests))
        .flatten();
    if let Some(ref reported) = units {
        let missing = reported
            .iter()
            .any(|unit| !raw.join(format!("{unit}.jsonl")).is_file());
        if missing && !force_clean {
            return run_check(job, config, raw, true, source_cache);
        }
    }
    Ok(units)
}

/// Run `cargo check` for one configuration, reusing sealed `raw` receipts when current.
fn check(
    job: &Job<'_>,
    config: Config,
    manifests_sha: &str,
    source_cache: &mut analysis_cache::SourceDigestCache,
) -> Result<CompilerRun, Unavailable> {
    let base = job.work.join(config.dir_name());
    let raw = base.join("raw");
    let dir = job.published.join(config.dir_name());
    if let Some((units, files)) =
        analysis_cache::valid_check_raw(&raw, job, &config.cfg_name(), manifests_sha, source_cache)
    {
        analysis_cache::publish_verified(&dir, &units, &files).ok_or_else(|| {
            Unavailable::Cache(std::io::Error::other(
                "cannot publish cached check receipts",
            ))
        })?;
        // Truncate any prior run's `cargo.log` so diagnostics reflect zero Cargo starts on hit.
        let _ = std::fs::write(base.join("cargo.log"), b"");
        return Ok(CompilerRun { config, dir, units });
    }
    let units = match run_check(job, &config, &raw, false, source_cache) {
        Ok(Some(units)) => units,
        Ok(None) => return Err(Unavailable::CargoCheckFailed(config)),
        Err(error) => {
            return Err(Unavailable::SpawnFailed {
                cause: Box::new(Unavailable::CargoCheckFailed(config)),
                error,
            })
        }
    };
    let units: Vec<_> = units.into_iter().collect();
    cache::copy_units(&raw, &dir, &units)?;
    let _ = analysis_cache::seal_check_raw(&raw, job, &config.cfg_name(), &units, manifests_sha);
    Ok(CompilerRun { config, dir, units })
}

pub(super) fn produce_for_scan(
    tools: &FactsTools,
    scan_root: &Path,
    manifest: &Path,
    cache: &Path,
    published: &Path,
    written_excludes_tests: Option<bool>,
    metadata: &mut WorkspaceMetadata<'_>,
) -> Result<(CompilerReceipts, Option<Unavailable>), Unavailable> {
    let excludes_tests = written_excludes_tests.unwrap_or_default();
    // Both sides are real paths: macOS `/var` is `/private/var`, and the driver compares text.
    let real = |path: &Path| {
        path.canonicalize()
            .map_err(|_| Unavailable::CargoCheckFailed(Config::Default))
    };
    let (scan_root, manifest) = (&real(scan_root)?, &real(manifest)?);
    let channel = channel().ok_or(Unavailable::ToolchainMissing)?;
    let rustc = toolchain(tools, channel)?;
    let sha = sha256();
    let binary = ensure(&tools.rustup, channel, &sha, cache)?;
    let key = sha256_hex(format!("{scan_root:?}\n{manifest:?}\n{excludes_tests}").as_bytes());
    let parent = cache.join(cache::WORK_DIR);
    let work = parent.join(format!("{channel}-{}-{}", &sha[..16], &key[..16]));
    std::fs::create_dir_all(parent).map_err(Unavailable::Cache)?;
    let work_guard =
        crate::facts_lock::acquire(&cache::lock_path(&work)).map_err(Unavailable::Cache)?;
    let lock = std::fs::read(manifest.with_file_name("Cargo.lock"))
        .map_err(|_| Unavailable::CargoCheckFailed(Config::Default))?;
    let lock_sha256 = sha256_hex(&lock);
    let answer = metadata
        .read(manifest)
        .map_err(|_| Unavailable::MetadataFailed)?;
    let members = members(answer, scan_root)?;
    // Cargo keeps a unit fresh when only `Cargo.lock` changed, and its raw file would carry the old hash. A
    // fresh member does not run the driver, so its registry entry (its crate id) must be of this member set:
    // one lock and one member set, one work directory.
    let identity = sha256_hex(format!("{lock_sha256}\n{:?}", members.roots).as_bytes());
    cache::prepare_work(&work, &identity).map_err(Unavailable::Cache)?;
    cache::prune_work(&work);
    let root = format!("{}/", scan_root.display());
    let target_triple = rustc
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .unwrap_or_default()
        .to_string();
    let job = Job {
        rustup: &tools.rustup,
        channel,
        manifest,
        driver: &binary,
        root: &root,
        driver_sha256: &sha,
        rustc: &rustc,
        target_triple: &target_triple,
        lock_sha256: &lock_sha256,
        identity: &identity,
        work: &work,
        published,
        donors: cache::donors(&work, channel, &key[..16]),
        members: &members,
        excludes_tests,
    };
    cache::reuse_shared_target(&job.donors, job.work, job.identity, || {
        let mut cmd = sealed(job.rustup, job.channel, "clean");
        cmd.args(["--workspace", "--locked", "--manifest-path"])
            .arg(job.manifest)
            .current_dir(job.manifest.parent().unwrap_or(job.manifest));
        cmd
    })
    .map_err(|error| Unavailable::SpawnFailed {
        cause: Box::new(Unavailable::CargoCheckFailed(Config::Default)),
        error,
    })?;
    let manifests_sha = analysis_cache::manifests_sha256(manifest, &members).unwrap_or_default();
    let mut source_cache = analysis_cache::SourceDigestCache::default();
    let checked = |_| {
        configs(&members)?
            .into_iter()
            .map(|config| check(&job, config, &manifests_sha, &mut source_cache))
            .collect::<Result<Vec<_>, _>>()
    };
    let (runs, check_failure) = match written_excludes_tests.map(checked).transpose() {
        Ok(runs) => (runs.unwrap_or_default(), None),
        Err(cause) => (Vec::new(), Some(cause)),
    };
    let analysis = indirect::build(&job, !runs.is_empty(), &manifests_sha, &mut source_cache);
    drop(work_guard);
    cache::prune_work(&work);
    let receipts = CompilerReceipts {
        rustc,
        target_triple,
        driver_sha256: sha,
        cargo_lock_sha256: lock_sha256,
        members: members.dirs,
        runs,
        analysis,
    };
    Ok((receipts, check_failure))
}

#[cfg(test)]
#[path = "rustc_facts_tests.rs"]
mod tests;
