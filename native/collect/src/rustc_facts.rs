// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The producer of compiler type-reach facts (AD-1047).
//!
//! It checks the pinned toolchain and `rustc-dev`, builds the rustc driver in a cache directory, and
//! runs `cargo check --all-targets` of the scanned workspace with the driver as
//! `RUSTC_WORKSPACE_WRAPPER`, once for each configuration of the matrix. Each unit writes one facts
//! file. The producer installs nothing and has no fallback: a failure is one typed cause, and the
//! reader keeps every gap of the syntax scan. `archkeel_rust_collector::type_reach` verifies the facts.
//!
//! Cargo skips a fresh unit, and the driver does not run for it. So the target and raw directories of a
//! configuration persist together. Each run writes the facts directory again from the raw files of the
//! units that Cargo reported, so a stale file of a removed crate never reaches the reader.

use archkeel_facts::identity::sha256_hex;
use archkeel_facts::type_reach::{Config, Unavailable};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::rustc_facts_cache as cache;
use crate::rustc_facts_command::{sealed, Job};
use crate::rustc_facts_members::{configs, flags, members, set_driver_vars};
use crate::rustc_facts_merge::compact;

#[path = "rustc_facts_indirect.rs"]
mod indirect;
pub(super) use indirect::read as read_indirect;

/// Each file of `tools/rustc-facts` that a build needs, with its path inside that crate.
macro_rules! driver_files {
    ($($name:literal),*) => {
        [$(($name, include_str!(concat!("../../../tools/rustc-facts/", $name)))),*]
    };
}

/// The toolchain file of the driver: its channel is the pin.
const TOOLCHAIN: &str = include_str!("../../../tools/rustc-facts/rust-toolchain.toml");

pub(crate) const SOURCES: &[(&str, &str)] = &driver_files![
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "src/body.rs",
    "src/bounds.rs",
    "src/formatting.rs",
    "src/holders.rs",
    "src/items.rs",
    "src/json.rs",
    "src/macro_calls.rs",
    "src/main.rs",
    "src/names.rs",
    "src/out.rs",
    "src/publication.rs",
    "src/reach.rs",
    "src/resolved.rs",
    "src/selected.rs",
    "src/state.rs",
    "src/test_registration.rs",
    "src/windows.rs",
    "src/written.rs",
    "src/written_bindings.rs",
    "src/written_cause.rs",
    "src/written_ops.rs",
    "src/written_origin.rs"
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
    let fail = |_: std::io::Error| Unavailable::DriverBuildFailed;
    for &(name, text) in SOURCES {
        let file = dir.join(name);
        std::fs::create_dir_all(file.parent().unwrap_or(&dir)).map_err(fail)?;
        std::fs::write(&file, text).map_err(fail)?;
    }
    let target = cache.join("driver-target");
    let built = sealed(rustup, channel, "build")
        .args(["--release", "--locked", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        // `rustc_private` is unstable: this is the stated limit of the driver on a stable toolchain.
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_TARGET_DIR", &target)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match built {
        Ok(status) if status.success() => {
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
    ) -> Result<FactsProduced, Unavailable> {
        let mut made = self.produce_for_scan(scan_root, manifest, cache, Some(false))?;
        match made.legacy_failure.take() {
            Some(cause) => Err(cause),
            None => Ok(made),
        }
    }

    pub(crate) fn produce_for_scan(
        &self,
        scan_root: &Path,
        manifest: &Path,
        cache: &Path,
        legacy_excludes_tests: Option<bool>,
    ) -> Result<FactsProduced, Unavailable> {
        produce(self, scan_root, manifest, cache, legacy_excludes_tests)
    }
}

/// The facts of one configuration.
pub(crate) struct FactsRun {
    pub(crate) config: Config,
    pub(crate) dir: PathBuf,
    pub(crate) units: Vec<String>,
    pub(crate) elapsed: Duration,
}

/// What the producer made, with the binding values that the reader expects.
pub(crate) struct FactsProduced {
    pub(crate) rustc: String,
    pub(crate) target_triple: String,
    pub(crate) driver_sha256: String,
    pub(crate) cargo_lock_sha256: String,
    /// The directory of each workspace member, relative to the scan root, with a closing slash.
    pub(crate) members: Vec<String>,
    pub(crate) runs: Vec<FactsRun>,
    pub(crate) legacy_failure: Option<Unavailable>,
    pub(crate) indirect: Value,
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
pub(crate) fn units_of(stdout: &str, members: &BTreeSet<String>) -> BTreeSet<String> {
    let mut units = BTreeSet::new();
    for message in stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        let text =
            |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        let member = text(&message, "manifest_path").is_some_and(|m| members.contains(&m));
        let kinds = message.pointer("/target/kind").and_then(Value::as_array);
        let script = kinds.is_some_and(|k| k.iter().any(|kind| kind == "custom-build"));
        let rmeta = message
            .get("filenames")
            .and_then(Value::as_array)
            .and_then(|all| {
                all.iter()
                    .filter_map(Value::as_str)
                    .find(|f| f.ends_with(".rmeta"))
                    .map(str::to_string)
            });
        if text(&message, "reason").as_deref() != Some("compiler-artifact") || !member || script {
            continue;
        }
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
    units
}

/// Run `cargo check` for one configuration: the units that it reported, or `None` when it fails.
fn run_check(
    job: &Job<'_>,
    config: &Config,
    raw: &Path,
) -> Result<Option<BTreeSet<String>>, std::io::Error> {
    let Some(base) = raw.parent() else {
        return Ok(None);
    };
    if std::fs::create_dir_all(raw).is_err() {
        return Ok(None);
    }
    let target = base.join("target");
    if let Some(old_target) = job
        .donors
        .iter()
        .map(|donor| donor.join(config.dir_name()).join("target"))
        .find(|target| target.is_dir())
    {
        cache::reuse_target(
            &old_target,
            &target,
            sealed(job.rustup, job.channel, "clean")
                .args(["--workspace", "--locked", "--manifest-path"])
                .arg(job.manifest)
                .current_dir(job.manifest.parent().unwrap_or(job.manifest)),
        )?;
    }
    let Ok(log) = std::fs::File::create(base.join("cargo.log")) else {
        return Ok(None);
    };
    let mut cmd = sealed(job.rustup, job.channel, "check");
    cmd.args([
        "--workspace",
        "--all-targets",
        "--locked",
        "--message-format=json",
    ])
    .args(flags(config))
    .arg("--manifest-path")
    .arg(job.manifest)
    .current_dir(job.manifest.parent().unwrap_or(job.manifest))
    .env("CARGO_TARGET_DIR", target)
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
    let log_path = base.join("cargo.log");
    let done = std::sync::atomic::AtomicBool::new(false);
    let output = std::thread::scope(|scope| {
        // Cargo writes a line to its log for each crate that it builds: that is progress.
        scope.spawn(|| watch_progress(&log_path, &done));
        let output = cmd.output();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        output
    })?;
    crate::progress::step();
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(output
        .status
        .success()
        .then(|| units_of(&text, &job.members.manifests)))
}

/// Count a step each time the log of cargo grows, until `done` is set.
fn watch_progress(log_path: &Path, done: &std::sync::atomic::AtomicBool) {
    let mut seen = 0;
    while !done.load(std::sync::atomic::Ordering::Relaxed) {
        let now = std::fs::metadata(log_path).map_or(0, |meta| meta.len());
        if now != seen {
            seen = now;
            crate::progress::step();
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// Run `cargo check` for one configuration, then write the facts directory.
fn check(job: &Job<'_>, config: Config) -> Result<FactsRun, Unavailable> {
    let base = job.work.join(config.dir_name());
    let (raw, facts) = (base.join("raw"), base.join("facts"));
    let started = Instant::now();
    let units = match run_check(job, &config, &raw) {
        Ok(Some(units)) => units,
        Ok(None) => return Err(Unavailable::CargoCheckFailed(config)),
        Err(error) => {
            return Err(Unavailable::SpawnFailed {
                cause: Box::new(Unavailable::CargoCheckFailed(config)),
                error,
            })
        }
    };
    compact(&raw, &facts, &units)?;
    let units = units.into_iter().collect();
    Ok(FactsRun {
        config,
        dir: facts,
        units,
        elapsed: started.elapsed(),
    })
}

fn produce(
    tools: &FactsTools,
    scan_root: &Path,
    manifest: &Path,
    cache: &Path,
    legacy_excludes_tests: Option<bool>,
) -> Result<FactsProduced, Unavailable> {
    let excludes_tests = legacy_excludes_tests.unwrap_or_default();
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
    let lock = std::fs::read(manifest.with_file_name("Cargo.lock"))
        .map_err(|_| Unavailable::CargoCheckFailed(Config::Default))?;
    let lock_sha256 = sha256_hex(&lock);
    let key = sha256_hex(format!("{}\n{excludes_tests}", manifest.display()).as_bytes());
    let work = cache
        .join("work")
        .join(format!("{channel}-{}-{}", &sha[..16], &key[..16]));
    let metadata = sealed(&tools.rustup, channel, "metadata")
        .args([
            "--format-version",
            "1",
            "--no-deps",
            "--locked",
            "--manifest-path",
        ])
        .arg(manifest)
        .output()
        .map_err(|error| Unavailable::SpawnFailed {
            cause: Box::new(Unavailable::MetadataFailed),
            error,
        })?;
    if !metadata.status.success() {
        return Err(Unavailable::MetadataFailed);
    }
    let members = members(&metadata.stdout, scan_root)?;
    // Cargo keeps a unit fresh when only `Cargo.lock` changed, and its raw file would carry the old hash. A
    // fresh member does not run the driver, so its registry entry (its crate id) must be of this member set:
    // one lock and one member set, one work directory.
    let marker = work.join("identity.sha256");
    let identity = sha256_hex(format!("{lock_sha256}\n{:?}", members.roots).as_bytes());
    if std::fs::read_to_string(&marker).ok().as_deref() != Some(identity.as_str()) {
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work)
            .and_then(|()| std::fs::write(&marker, &identity))
            .map_err(|_| Unavailable::CargoCheckFailed(Config::Default))?;
    }

    cache::prune_work(&work);
    let root = format!("{}/", scan_root.display());
    let job = Job {
        rustup: &tools.rustup,
        channel,
        manifest,
        driver: &binary,
        root: &root,
        driver_sha256: &sha,
        lock_sha256: &lock_sha256,
        work: &work,
        donors: cache::donors(&work, channel, &key[..16], &identity),
        members: &members,
        excludes_tests,
    };
    let checked = |_| {
        configs(&members)?
            .into_iter()
            .map(|config| check(&job, config))
            .collect::<Result<Vec<_>, _>>()
    };
    let (runs, legacy_failure) = match legacy_excludes_tests.map(checked).transpose() {
        Ok(runs) => (runs.unwrap_or_default(), None),
        Err(cause) => (Vec::new(), Some(cause)),
    };
    let indirect = indirect::build(&job);
    let target_triple = rustc
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .unwrap_or_default()
        .to_string();
    Ok(FactsProduced {
        rustc,
        target_triple,
        driver_sha256: sha,
        cargo_lock_sha256: lock_sha256,
        members: members.dirs,
        runs,
        legacy_failure,
        indirect,
    })
}

#[cfg(test)]
#[path = "rustc_facts_tests.rs"]
mod tests;
