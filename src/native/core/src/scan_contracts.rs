// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the authoritative contract tree and checked launch inputs of a scan contract.

#[cfg(test)]
use std::cell::Cell;
use std::cell::RefCell;

use archkeel_collect::migration::MIGRATION_HINT;
use archkeel_collect::{
    ContractDirectories, ContractFiles, Identity, LanguagePrepared, PhaseClock, PrepareError,
    Refusal, RefusalKind, Scanned,
};
use archkeel_contract::policy::{
    assemble_directory_tree, ReadFailure, TreeError, TreeReader, NODE_FILE,
};
use archkeel_contract::{Rule, ScanScope};
use archkeel_facts::data::file_sizes::FileSizeInventory;

use crate::contract::{self, Usable};
use crate::contract_operation::RepositoryReader;
use crate::part::Part;
use crate::refusal::Error;

pub(crate) struct PreparedScan {
    pub(crate) collector: LanguagePrepared,
    pub(crate) contracts: (Usable, u64),
}

/// A part with unavailable preparation inputs can still have an UNKNOWN frame.
pub(crate) type Preflight = Result<PreparedScan, Refusal>;

/// One validated contract tree, its verified root bytes, and its discovered parts from a single
/// guarded directory assembly.
pub(crate) struct AuthoritativeTree {
    pub(crate) usable: Usable,
    pub(crate) root_bytes: Vec<u8>,
    pub(crate) parts: Vec<Part>,
    pub(crate) root_scan: Option<ScanScope>,
}

#[cfg(test)]
thread_local! {
    pub(crate) static CAPABILITY_DECISIONS: Cell<usize> = const { Cell::new(0) };
    static ROOT_CONTRACT_READS: Cell<usize> = const { Cell::new(0) };
}

/// Number of root `.archkeel.json` reads performed through the scan contract loader on this thread.
#[cfg(test)]
pub(crate) fn root_contract_read_count() -> usize {
    ROOT_CONTRACT_READS.get()
}

struct RootCapturingReader<'a> {
    inner: &'a RepositoryReader,
    root_bytes: RefCell<Option<Vec<u8>>>,
}

impl<'a> RootCapturingReader<'a> {
    fn new(inner: &'a RepositoryReader) -> Self {
        Self {
            inner,
            root_bytes: RefCell::new(None),
        }
    }

    fn take_root_bytes(&self) -> Option<Vec<u8>> {
        self.root_bytes.borrow_mut().take()
    }
}

impl TreeReader for RootCapturingReader<'_> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        let result = self.inner.read(path)?;
        if path == archkeel_contract::policy::NODE_FILE {
            #[cfg(test)]
            ROOT_CONTRACT_READS.with(|count| count.set(count.get() + 1));
            if let Some(bytes) = &result {
                *self.root_bytes.borrow_mut() = Some(bytes.clone());
            }
        }
        Ok(result)
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        self.inner.child_dirs(dir)
    }
}

fn format_assembly_error(error: TreeError, root_bytes: Option<Vec<u8>>) -> String {
    if matches!(error, TreeError::MissingRoot) {
        return format!("the core cannot read the contract {NODE_FILE}; {MIGRATION_HINT}");
    }
    if root_bytes.as_deref().is_some_and(contract::is_flat) {
        return format!(
            "RETIRED FORMAT: {NODE_FILE}: not a marker-6 contract node (the flat contract file was removed in 5.0). \
             Run `archkeel init` to draft `.archkeel.json` nodes, or rewrite the contract as nodes by hand"
        );
    }
    format!("directory contract: {error}")
}

/// Load and validate one authoritative contract tree, verify the digest of its root bytes, and
/// discover all system parts under `ContractDirectories::guarded()`.
pub(crate) fn load_authoritative_tree(
    directories: ContractDirectories,
) -> Result<(ContractDirectories, AuthoritativeTree), Error> {
    let reader = RepositoryReader(directories);
    let outcome = reader.0.guarded(|| {
        let capturing = RootCapturingReader::new(&reader);
        let tree = assemble_directory_tree(&capturing)
            .map_err(|error| format_assembly_error(error, capturing.take_root_bytes()))?;
        let root_bytes = capturing
            .take_root_bytes()
            .ok_or_else(|| format!("the core cannot read the contract {NODE_FILE}"))?;
        let usable = contract::usable_of_tree(&tree);
        if archkeel_facts::identity::sha256_hex(&root_bytes) != usable.root.digest().as_text() {
            return Err(format!("contract root digest mismatch for {NODE_FILE}"));
        }
        let root_scan = tree
            .root()
            .components()
            .first()
            .and_then(|component| component.scan().clone());
        let parts = crate::part::parts_of(&tree, &reader)?;
        Ok(AuthoritativeTree {
            usable,
            root_bytes,
            parts,
            root_scan,
        })
    });
    match outcome {
        Ok(Ok(auth)) => Ok((reader.0, auth)),
        Ok(Err(message)) => Err(Error::contract(message)),
        Err(_) => Err(Error::contract(
            "the contract store cannot take its read guard",
        )),
    }
}

/// Check capability requirements for one prepared collector against the validated contract tree
/// and bind compiler requirements before collection.
pub(crate) fn bind_part_capabilities(
    collector: &mut LanguagePrepared,
    usable: &Usable,
) -> Result<(), Error> {
    let intent = usable.collection_intent();
    #[cfg(test)]
    CAPABILITY_DECISIONS.with(|count| count.set(count.get() + 1));
    let requirements = crate::capability::Capability::requirements(
        collector.language,
        &intent,
        collector.namespace(),
    )
    .map_err(Error::contract)?;
    collector.bind_contract(&requirements);
    // Forward `scan.exclude` out-of-band so Option B keeps the frozen 10.0.0 request schema intact.
    collector.set_excluded(usable.node_walk.excluded.clone());
    Ok(())
}

/// Convert a contract `ScanScope` into the primitive tuple expected by `archkeel-collect`.
pub(crate) fn scan_tuple(scan: &ScanScope) -> (&str, &[String], &str, Option<&str>) {
    (
        scan.language().as_str(),
        scan.roots().as_slice(),
        scan.namespace().as_str(),
        scan.tsconfig().as_deref(),
    )
}

/// Preflight a single-part scan with an explicit configuration path (also called by `dual_run_tests`).
#[cfg(test)]
pub(crate) fn preflight(
    identity: &Identity<'_>,
    max_bytes: u64,
    explorer: bool,
    clock: Option<&PhaseClock>,
) -> Result<Preflight, Error> {
    preflight_single(identity, max_bytes, false, explorer, clock)
}

/// Preflight a single-part verification scan with optional or explicit `archkeel.toml`, loading
/// the contract tree once under `ContractDirectories::guarded()`.
pub(crate) fn preflight_single(
    identity: &Identity<'_>,
    max_bytes: u64,
    config_optional: bool,
    _explorer: bool,
    clock: Option<&PhaseClock>,
) -> Result<Preflight, Error> {
    if !config_optional {
        // Preserve strict explicit-config preflight ordering (e.g., missing explicit `--config`
        // refuses before reporting unrelated contract errors, and invalid config still validates
        // the contract if present).
        return preflight_explicit(identity, max_bytes, clock);
    }
    let directories = match ContractFiles::directory(identity, max_bytes) {
        Ok(directories) => directories,
        Err(refusal) => return map_input_refusal(refusal),
    };
    let (directories, auth) = load_authoritative_tree(directories)?;
    let config_dir = identity.config.rsplit_once('/').map_or("", |(dir, _)| dir);
    let part_scan = if config_dir.is_empty() {
        auth.root_scan.as_ref()
    } else {
        let index = crate::part::part_at(&auth.parts, config_dir).map_err(Error::contract)?;
        auth.parts[index].scan.as_ref()
    };
    let repo = match ContractFiles::prepare_repository(
        &directories,
        identity,
        (NODE_FILE.to_owned(), auth.root_bytes),
    ) {
        Ok(repo) => repo,
        Err(refusal) => return map_input_refusal(refusal),
    };
    let mut collector = match LanguagePrepared::prepare_part(
        &repo,
        config_dir,
        Some((identity.config, true)),
        part_scan.map(scan_tuple),
        true,
        clock,
    ) {
        Ok(prepared) => prepared,
        Err(PrepareError::Configuration { refusal, .. }) => return Err(Error::Refused(refusal)),
        Err(PrepareError::Input(refusal)) => return map_input_refusal(refusal),
    };
    bind_part_capabilities(&mut collector, &auth.usable)?;
    Ok(Ok(PreparedScan {
        collector,
        contracts: (auth.usable, 0),
    }))
}

fn preflight_explicit(
    identity: &Identity<'_>,
    max_bytes: u64,
    clock: Option<&PhaseClock>,
) -> Result<Preflight, Error> {
    let mut collector = match LanguagePrepared::prepare(identity, Some(max_bytes), clock, false) {
        Ok(prepared) => prepared,
        Err(PrepareError::Configuration { refusal, contract }) => {
            if let Some(files) = contract {
                return try_merge_contract_scan(identity, &files, max_bytes, refusal, clock);
            }
            return Err(Error::Refused(refusal));
        }
        Err(PrepareError::Input(refusal)) => return map_input_refusal(refusal),
    };
    let contract = collector
        .contract
        .as_ref()
        .ok_or_else(|| Error::contract("verification requires a contract"))?;
    let (_, auth) = prepared_authoritative(contract, max_bytes, identity.config)?;
    if let Some(scan) = part_scan_for(&auth, identity.config) {
        collector
            .reconcile_declared_scan(identity.config, scan_tuple(scan))
            .map_err(Error::Refused)?;
    }
    bind_part_capabilities(&mut collector, &auth.usable)?;
    Ok(Ok(PreparedScan {
        collector,
        contracts: (auth.usable, 0),
    }))
}

fn part_scan_for<'a>(auth: &'a AuthoritativeTree, config_path: &str) -> Option<&'a ScanScope> {
    let config_dir = config_path.rsplit_once('/').map_or("", |(dir, _)| dir);
    if config_dir.is_empty() {
        auth.root_scan.as_ref()
    } else {
        auth.parts
            .iter()
            .find(|part| part.dir == config_dir)
            .and_then(|part| part.scan.as_ref())
    }
}

/// When `.archkeel.json` declares `scan` and `archkeel.toml` only provides technical overrides
/// (omitting `roots`/`namespace`), merge them cleanly; otherwise report the contract or config
/// refusal in the established order.
fn try_merge_contract_scan(
    identity: &Identity<'_>,
    files: &ContractFiles,
    max_bytes: u64,
    original_refusal: Refusal,
    clock: Option<&PhaseClock>,
) -> Result<Preflight, Error> {
    let (directories, auth) = prepared_authoritative(files, max_bytes, identity.config)?;
    let config_dir = identity.config.rsplit_once('/').map_or("", |(dir, _)| dir);
    let Some(scan) = part_scan_for(&auth, identity.config).cloned() else {
        return Err(Error::Refused(original_refusal));
    };
    let repo = match ContractFiles::prepare_repository(
        &directories,
        identity,
        (NODE_FILE.to_owned(), auth.root_bytes),
    ) {
        Ok(repo) => repo,
        Err(refusal) => return map_input_refusal(refusal),
    };
    let mut merged = match LanguagePrepared::prepare_part(
        &repo,
        config_dir,
        Some((identity.config, false)),
        Some(scan_tuple(&scan)),
        true,
        clock,
    ) {
        Ok(prepared) => prepared,
        Err(PrepareError::Configuration { refusal, .. }) => return Err(Error::Refused(refusal)),
        Err(PrepareError::Input(refusal)) => return map_input_refusal(refusal),
    };
    bind_part_capabilities(&mut merged, &auth.usable)?;
    Ok(Ok(PreparedScan {
        collector: merged,
        contracts: (auth.usable, 0),
    }))
}

fn map_input_refusal(refusal: Refusal) -> Result<Preflight, Error> {
    match refusal.kind {
        RefusalKind::Contract | RefusalKind::ParseWork => Err(Error::Refused(refusal)),
        RefusalKind::Project | RefusalKind::Unsupported => Ok(Err(refusal)),
    }
}

/// Batch-measure every `file_size` rule of the validated contract once, sharing listings and file
/// reads across overlapping rules.
pub(crate) fn file_sizes(
    scanned: &Scanned,
    contract: &Usable,
    max_bytes: u64,
) -> FileSizeInventory {
    let rules: Vec<(&str, &[String], &[String], u64)> = contract
        .root
        .rules()
        .iter()
        .filter_map(|rule| match rule {
            Rule::FileSize(rule) => Some((
                rule.head().id().as_text(),
                rule.source().include().as_slice(),
                rule.source().exclude().as_slice(),
                *rule.max_lines(),
            )),
            _ => None,
        })
        .collect();
    if rules.is_empty() {
        return FileSizeInventory::new();
    }
    scanned.measure_file_sizes(&rules, max_bytes)
}

/// Read the marker-6 contract tree under `ContractDirectories::guarded()` before collection.
fn prepared_authoritative(
    files: &ContractFiles,
    max_bytes: u64,
    config: &str,
) -> Result<(ContractDirectories, AuthoritativeTree), Error> {
    let (path, bytes) = &files.file;
    if contract::is_flat(bytes) {
        return Err(Error::contract(format!(
            "RETIRED FORMAT: {path}: not a marker-6 contract node (the flat contract file was removed in 5.0). \
             Run `archkeel init` to draft `.archkeel.json` nodes, or rewrite the contract as nodes by hand"
        )));
    }
    let directories = files
        .directories(max_bytes)
        .map_err(|refusal| Error::contract(refusal.to_string()))?;
    let (directories, auth) = load_authoritative_tree(directories)?;
    let config_dir = config.rsplit_once('/').map_or("", |(dir, _)| dir);
    if !config_dir.is_empty() {
        crate::part::part_at(&auth.parts, config_dir).map_err(Error::contract)?;
    }
    Ok((directories, auth))
}

#[cfg(test)]
mod contract_file_tests {
    /// The collector reads the root node under the name that the contract crate gives it (one name, two crates).
    #[test]
    fn the_collector_and_the_contract_crate_name_one_root_node() {
        assert_eq!(
            archkeel_collect::LanguagePrepared::contract_file(),
            archkeel_contract::policy::NODE_FILE
        );
    }
}
