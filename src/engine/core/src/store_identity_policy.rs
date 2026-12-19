// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Normalized collection-policy extraction for `evidence_key` and `decision_key`.

use std::collections::BTreeMap;

use archkeel_contract::policy::NODE_FILE;
use archkeel_contract::Rule;
use archkeel_facts::identity::sha256_hex;
use archkeel_runner::{
    rust_navigation_available, snapshot_digests, ContractDirectories, ContractFiles,
    DirectoryReadError, Identity, LanguagePrepared, PartPolicy, PrepareError, SourceInventory,
};
use serde::Serialize;

use crate::capability::Capability;
use crate::contract::Usable;
use crate::provenance;
use crate::refusal::Error;
use crate::scan_contracts::{
    load_authoritative_tree, map_input_refusal, scan_tuple, AuthoritativeTree,
};

pub(super) struct PolicyQuery<'a> {
    pub(super) system: bool,
    pub(super) discover_root: bool,
    pub(super) rust_navigation: Option<bool>,
    pub(super) config_path: &'a str,
    pub(super) config_optional: bool,
}

const MAX_BYTES: u64 = 64 << 20;
const CONNECTORS_FILE: &str = ".archkeel.connectors.json";

#[derive(Serialize)]
pub(super) struct NormalizedPartPolicy {
    pub(super) part_id: String,
    pub(super) part_dir: String,
    pub(super) policy: PartPolicy,
    pub(super) compiler_facts_needed: bool,
}

#[derive(Serialize)]
pub(super) struct CollectionPolicy<'a> {
    pub(super) mode: &'a str,
    pub(super) system: bool,
    pub(super) discover_root: bool,
    pub(super) config_path: &'a str,
    pub(super) config_optional: bool,
    pub(super) parts: Vec<NormalizedPartPolicy>,
    pub(super) node_walk_excluded: Vec<String>,
    pub(super) limit_globs: Vec<(Vec<String>, Vec<String>)>,
}

pub(super) struct ComputedInputs<'a> {
    pub inventory: SourceInventory,
    pub rust_src: Option<String>,
    pub collection_policy: CollectionPolicy<'a>,
    pub contract_revision: Option<String>,
    pub provenance_digest: String,
    pub contract_files: BTreeMap<String, String>,
}

pub(super) fn hash_json<T: Serialize>(value: &T) -> Result<String, Error> {
    let encoded =
        serde_json::to_vec(value).map_err(|err| Error::Request(format!("json encode: {err}")))?;
    Ok(sha256_hex(&encoded))
}

fn collect_inventory_and_rust_src(
    identity: &Identity<'_>,
    extra_paths: &[String],
    rust_navigation: Option<bool>,
) -> Result<(SourceInventory, Option<String>), Error> {
    let check_rust = rust_navigation != Some(false);
    let (inv_res, rust_src) = std::thread::scope(|scope| {
        let inv_h = scope.spawn(|| snapshot_digests(identity, extra_paths));
        let rust_h = check_rust.then(|| scope.spawn(rust_navigation_available));
        let inv = inv_h.join();
        let src = rust_h.and_then(|h| h.join().ok().flatten());
        (inv, src)
    });
    let inventory = inv_res
        .map_err(|_| Error::Request("snapshot_digests worker panicked".to_owned()))?
        .map_err(Error::Refused)?;
    Ok((inventory, rust_src))
}

pub(super) fn compute_discovery_inputs<'a>(
    query: &PolicyQuery<'a>,
    identity: &Identity<'_>,
) -> Result<ComputedInputs<'a>, Error> {
    let extra = if query.system {
        vec![CONNECTORS_FILE.to_owned()]
    } else {
        Vec::new()
    };
    let (inventory, rust_src) =
        collect_inventory_and_rust_src(identity, &extra, query.rust_navigation)?;
    let policies =
        LanguagePrepared::prepare_discovery_policies(identity, query.config_optional, &inventory)
            .map_err(|err| match err {
            PrepareError::Input(r) | PrepareError::Configuration { refusal: r, .. } => {
                Error::Refused(r)
            }
        })?;
    let mut parts: Vec<NormalizedPartPolicy> = policies
        .into_iter()
        .map(|(part_id, policy)| NormalizedPartPolicy {
            part_dir: part_id.clone(),
            part_id,
            policy,
            compiler_facts_needed: false,
        })
        .collect();
    parts.sort_by(|a, b| {
        a.part_id
            .cmp(&b.part_id)
            .then_with(|| a.part_dir.cmp(&b.part_dir))
    });
    let policy = CollectionPolicy {
        mode: "discovery",
        system: query.system,
        discover_root: query.discover_root,
        config_path: query.config_path,
        config_optional: query.config_optional,
        parts,
        node_walk_excluded: Vec::new(),
        limit_globs: Vec::new(),
    };
    Ok(ComputedInputs {
        inventory,
        rust_src,
        collection_policy: policy,
        contract_revision: None,
        provenance_digest: "none".to_owned(),
        contract_files: BTreeMap::new(),
    })
}

pub(super) fn compute_verification_inputs<'a>(
    query: &PolicyQuery<'a>,
    identity: &Identity<'_>,
) -> Result<ComputedInputs<'a>, Error> {
    let initial_extra = if query.system {
        vec![CONNECTORS_FILE.to_owned()]
    } else {
        vec![query.config_path.to_owned()]
    };
    let check_rust = query.rust_navigation != Some(false);
    let (tree_res, inv_res, rust_src) = std::thread::scope(|scope| {
        let tree_h = scope.spawn(|| {
            let directories =
                ContractFiles::directory(identity, MAX_BYTES).map_err(Error::Refused)?;
            load_authoritative_tree(directories, true)
        });
        let inv_h = scope.spawn(|| snapshot_digests(identity, &initial_extra));
        let rust_h = check_rust.then(|| scope.spawn(rust_navigation_available));
        let tree = tree_h.join();
        let inv = inv_h.join();
        let src = rust_h.and_then(|h| h.join().ok().flatten());
        (tree, inv, src)
    });
    let (directories, auth) =
        tree_res.map_err(|_| Error::Request("contract tree worker panicked".to_owned()))??;
    let mut inventory = inv_res
        .map_err(|_| Error::Request("snapshot_digests worker panicked".to_owned()))?
        .map_err(Error::Refused)?;
    if query.system {
        let extra_paths = verification_extra_paths(true, query.config_path, &auth);
        if extra_paths
            .iter()
            .any(|p| !inventory.entries.contains_key(p))
        {
            inventory = snapshot_digests(identity, &extra_paths).map_err(Error::Refused)?;
        }
    }
    let prov_digest = provenance_docs_digest(&directories, &auth.usable, &inventory)?;
    let contract_files = crate::scan::contract_files(NODE_FILE, &auth.usable);
    let revision = Some(auth.usable.revision.clone());
    let mut node_walk_excluded = auth.usable.node_walk.excluded.clone();
    node_walk_excluded.sort();
    let limit_globs = normalized_limit_globs(&auth.usable);
    let parts = if query.system {
        resolve_system_policies(&directories, &inventory, auth)?
    } else {
        vec![resolve_single_policy(
            identity,
            &directories,
            &inventory,
            auth,
            query.config_optional,
        )?]
    };
    let policy = CollectionPolicy {
        mode: "verification",
        system: query.system,
        discover_root: query.discover_root,
        config_path: query.config_path,
        config_optional: query.config_optional,
        parts,
        node_walk_excluded,
        limit_globs,
    };
    Ok(ComputedInputs {
        inventory,
        rust_src,
        collection_policy: policy,
        contract_revision: revision,
        provenance_digest: prov_digest,
        contract_files,
    })
}

fn verification_extra_paths(
    system: bool,
    config_path: &str,
    auth: &AuthoritativeTree,
) -> Vec<String> {
    if !system {
        return vec![config_path.to_owned()];
    }
    let mut paths: Vec<String> = auth
        .parts
        .iter()
        .filter_map(|p| p.config_path.clone())
        .collect();
    paths.push(CONNECTORS_FILE.to_owned());
    paths
}

fn provenance_docs_digest(
    directories: &ContractDirectories,
    usable: &Usable,
    inventory: &SourceInventory,
) -> Result<String, Error> {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for reference in provenance::cited(usable) {
        if !provenance::normal(&reference) {
            map.insert(reference, "unread".to_owned());
            continue;
        }
        if let Some(digest) = inventory.entries.get(&reference) {
            map.insert(reference, digest.clone());
            continue;
        }
        let digest = match directories.read(&reference) {
            Ok(Some(bytes)) => sha256_hex(&bytes),
            Ok(None)
            | Err(
                DirectoryReadError::Unreadable
                | DirectoryReadError::Escape
                | DirectoryReadError::Changed
                | DirectoryReadError::Residue
                | DirectoryReadError::Misplaced
                | DirectoryReadError::Leftover,
            ) => "unread".to_owned(),
            Err(DirectoryReadError::TooMany) => {
                return Err(Error::contract(
                    "provenance read exceeds the repository work budget",
                ));
            }
        };
        map.insert(reference, digest);
    }
    hash_json(&map)
}

fn normalized_limit_globs(usable: &Usable) -> Vec<(Vec<String>, Vec<String>)> {
    let mut globs: Vec<(Vec<String>, Vec<String>)> = usable
        .root
        .rules()
        .iter()
        .filter_map(|rule| match rule {
            Rule::Limit(limit) => Some((
                limit.source().include().clone(),
                limit.source().exclude().clone(),
            )),
            _ => None,
        })
        .collect();
    globs.sort();
    globs
}

fn compiler_facts_needed(collector: &LanguagePrepared, usable: &Usable) -> Result<bool, Error> {
    let intent = usable.collection_intent();
    let reqs = Capability::requirements(collector.language, &intent, collector.namespace())
        .map_err(Error::contract)?;
    Ok(!reqs.is_empty())
}

fn resolve_system_policies(
    directories: &ContractDirectories,
    inventory: &SourceInventory,
    auth: AuthoritativeTree,
) -> Result<Vec<NormalizedPartPolicy>, Error> {
    let AuthoritativeTree {
        usable,
        root_bytes,
        parts,
        ..
    } = auth;
    if parts.is_empty() {
        return Err(Error::contract(
            "the contract tree holds no part: no component directory declares scan or holds an archkeel.toml",
        ));
    }
    let repo = ContractFiles::from_inventory(
        directories,
        &inventory.canonical_root,
        &inventory.git_head,
        inventory.dirty,
        (NODE_FILE.to_owned(), root_bytes),
    )
    .map_err(Error::Refused)?;
    let mut out = Vec::with_capacity(parts.len());
    for (index, part) in parts.iter().enumerate() {
        let config_source = part.config_path.as_deref().map(|p| (p, false));
        let declared_scan = part.scan.as_ref().map(scan_contracts_tuple);
        let collector = prepare_part_err(LanguagePrepared::prepare_part(
            &repo,
            &part.dir,
            config_source,
            declared_scan,
            index == 0,
            None,
        ))?;
        let needed = compiler_facts_needed(&collector, &usable)?;
        out.push(NormalizedPartPolicy {
            part_id: part.id.clone(),
            part_dir: part.dir.clone(),
            policy: collector.policy(),
            compiler_facts_needed: needed,
        });
    }
    out.sort_by(|a, b| {
        a.part_id
            .cmp(&b.part_id)
            .then_with(|| a.part_dir.cmp(&b.part_dir))
    });
    Ok(out)
}

fn scan_contracts_tuple(
    scan: &archkeel_contract::ScanScope,
) -> (&str, &[String], &str, Option<&str>) {
    scan_tuple(scan)
}

fn resolve_single_policy(
    identity: &Identity<'_>,
    directories: &ContractDirectories,
    inventory: &SourceInventory,
    auth: AuthoritativeTree,
    config_optional: bool,
) -> Result<NormalizedPartPolicy, Error> {
    let config_dir = identity.config.rsplit_once('/').map_or("", |(dir, _)| dir);
    let part_scan = if config_dir.is_empty() {
        auth.root_scan.as_ref()
    } else {
        let index = crate::part::part_at(&auth.parts, config_dir).map_err(Error::contract)?;
        auth.parts.get(index).and_then(|p| p.scan.as_ref())
    };
    let repo = ContractFiles::from_inventory(
        directories,
        &inventory.canonical_root,
        &inventory.git_head,
        inventory.dirty,
        (NODE_FILE.to_owned(), auth.root_bytes.clone()),
    )
    .map_err(Error::Refused)?;
    let collector = match LanguagePrepared::prepare_part(
        &repo,
        config_dir,
        Some((identity.config, config_optional)),
        part_scan.map(scan_tuple),
        false,
        None,
    ) {
        Ok(prepared) => prepared,
        Err(PrepareError::Configuration { refusal, .. }) => return Err(Error::Refused(refusal)),
        Err(PrepareError::Input(refusal)) => {
            if config_optional {
                match map_input_refusal(refusal) {
                    Ok(Err(refusal)) | Err(Error::Refused(refusal)) => {
                        return Err(Error::Refused(refusal))
                    }
                    Err(other) => return Err(other),
                    Ok(Ok(_)) => return Err(Error::contract("unexpected preflight success")),
                }
            } else {
                return Err(Error::Refused(refusal));
            }
        }
    };
    let needed = compiler_facts_needed(&collector, &auth.usable)?;
    Ok(NormalizedPartPolicy {
        part_id: String::new(),
        part_dir: config_dir.to_owned(),
        policy: collector.policy(),
        compiler_facts_needed: needed,
    })
}

fn prepare_part_err(
    result: Result<LanguagePrepared, PrepareError>,
) -> Result<LanguagePrepared, Error> {
    result.map_err(|err| match err {
        PrepareError::Input(r) | PrepareError::Configuration { refusal: r, .. } => {
            Error::Refused(r)
        }
    })
}
