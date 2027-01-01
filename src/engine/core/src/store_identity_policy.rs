// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Normalized collection-policy extraction for `evidence_key` and `decision_key`.

use std::collections::BTreeMap;

use archkeel_contract::policy::NODE_FILE;
use archkeel_facts::identity::sha256_hex;
use archkeel_runner::{
    scope_toolchain_identity, snapshot_digests, CodeIndex, ContractDirectories, ContractFiles,
    DirectoryReadError, Identity, LanguagePrepared, PartPolicy, PrepareError, SourceInventory,
    ToolchainIdentity,
};
use archkeel_store::CURRENT_STORE_FORMAT;
use serde::Serialize;

use crate::contract::Usable;
use crate::provenance;
use crate::refusal::Error;
use crate::scan_contracts::{
    file_size_limits, load_authoritative_tree, map_input_refusal, scan_tuple, AuthoritativeTree,
};

pub(super) struct PolicyQuery<'a> {
    pub(super) system: bool,
    pub(super) discover_root: bool,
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
    pub raw_digest: String,
    pub collection_policy: CollectionPolicy<'a>,
    pub contract_revision: Option<String>,
    pub provenance_digest: String,
    pub verification: Option<Box<AuthoritativeTree>>,
    pub directories: Option<ContractDirectories>,
}

/// Verification identity computed alongside a discovery check from the same tree inventory.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct VerificationIdentityReport {
    pub(crate) evidence_key: String,
    pub(crate) decision_key: String,
    pub(crate) git_head: String,
}

pub(super) fn hash_json<T: Serialize>(value: &T) -> Result<String, Error> {
    let encoded =
        serde_json::to_vec(value).map_err(|err| Error::Request(format!("json encode: {err}")))?;
    Ok(sha256_hex(&encoded))
}

pub(super) fn hash_keys(
    build_id: &str,
    win_digest: &str,
    inputs: &ComputedInputs<'_>,
    tools: &ToolchainIdentity,
) -> Result<(String, String), Error> {
    let evidence_key = hash_json(&(
        CURRENT_STORE_FORMAT,
        build_id,
        &inputs.inventory.digest,
        &tools.base,
        &inputs.collection_policy,
    ))?;
    let decision_key = hash_json(&(
        CURRENT_STORE_FORMAT,
        build_id,
        &evidence_key,
        &inputs.contract_revision,
        &inputs.provenance_digest,
        win_digest,
        &tools.compiler,
    ))?;
    Ok((evidence_key, decision_key))
}

pub(super) fn compute_discovery_inputs<'a>(
    query: &PolicyQuery<'a>,
    identity: &Identity<'_>,
) -> Result<ComputedInputs<'a>, Error> {
    let extra = query
        .system
        .then(|| CONNECTORS_FILE.to_owned())
        .into_iter()
        .collect::<Vec<_>>();
    let directories =
        ContractFiles::directory(identity, MAX_BYTES, None).map_err(Error::Refused)?;
    let listing = directories.listing().map_err(Error::Refused)?;
    let inventory = snapshot_digests(identity, listing, &extra).map_err(Error::Refused)?;
    let policies = prepare_part_err(LanguagePrepared::prepare_discovery_policies(
        identity,
        query.config_optional,
        &inventory,
    ))?;
    let mut parts: Vec<NormalizedPartPolicy> = policies
        .into_iter()
        .map(|(part_id, policy)| NormalizedPartPolicy {
            part_dir: part_id.clone(),
            part_id,
            policy,
        })
        .collect();
    parts.sort_by(|a, b| (&a.part_id, &a.part_dir).cmp(&(&b.part_id, &b.part_dir)));
    let raw_digest = inventory.digest.clone();
    Ok(ComputedInputs {
        inventory,
        raw_digest,
        collection_policy: CollectionPolicy {
            mode: "discovery",
            system: query.system,
            discover_root: query.discover_root,
            config_path: query.config_path,
            config_optional: query.config_optional,
            parts,
            node_walk_excluded: Vec::new(),
            limit_globs: Vec::new(),
        },
        contract_revision: None,
        provenance_digest: "none".to_owned(),
        verification: None,
        directories: Some(directories),
    })
}

pub(super) fn finish_verification_inputs<'a>(
    query: &PolicyQuery<'a>,
    identity: &Identity<'_>,
    directories: &ContractDirectories,
    inventory: SourceInventory,
    auth: AuthoritativeTree,
) -> Result<ComputedInputs<'a>, Error> {
    let prov_digest = provenance_docs_digest(directories, &auth.usable, &inventory)?;
    let revision = Some(auth.usable.revision.clone());
    let mut node_walk_excluded = auth.usable.node_walk.excluded.clone();
    node_walk_excluded.sort();
    let limit_globs = normalized_limit_globs(&auth.usable);
    let parts = if query.system {
        resolve_system_policies(directories, &inventory, &auth)?
    } else {
        vec![resolve_single_policy(
            identity,
            directories,
            &inventory,
            &auth,
            query.config_optional,
        )?]
    };
    let raw_digest = inventory.digest.clone();
    Ok(ComputedInputs {
        inventory,
        raw_digest,
        collection_policy: CollectionPolicy {
            mode: "verification",
            system: query.system,
            discover_root: query.discover_root,
            config_path: query.config_path,
            config_optional: query.config_optional,
            parts,
            node_walk_excluded,
            limit_globs,
        },
        contract_revision: revision,
        provenance_digest: prov_digest,
        verification: Some(Box::new(auth)),
        directories: None,
    })
}

pub(super) fn compute_verification_inputs<'a>(
    query: &PolicyQuery<'a>,
    identity: &Identity<'_>,
) -> Result<ComputedInputs<'a>, Error> {
    let initial_extra = vec![if query.system {
        CONNECTORS_FILE
    } else {
        query.config_path
    }
    .to_owned()];
    let directories =
        ContractFiles::directory(identity, MAX_BYTES, None).map_err(Error::Refused)?;
    // A listing error joins with the inventory, so a contract error keeps its precedence.
    let listing = directories.listing().cloned();
    let (tree_res, inv_res) = std::thread::scope(|scope| {
        let tree_h = scope.spawn(|| load_authoritative_tree(directories, true));
        let inv_h = scope.spawn(|| {
            listing.and_then(|listing| snapshot_digests(identity, &listing, &initial_extra))
        });
        (tree_h.join(), inv_h.join())
    });
    let (directories, auth) =
        tree_res.map_err(|_| Error::Request("contract tree worker panicked".to_owned()))??;
    let mut inventory = inv_res
        .map_err(|_| Error::Request("snapshot_digests worker panicked".to_owned()))?
        .map_err(Error::Refused)?;
    if query.system {
        let mut extra_paths: Vec<String> = auth
            .parts
            .iter()
            .filter_map(|p| p.config_path.clone())
            .collect();
        extra_paths.push(CONNECTORS_FILE.to_owned());
        if extra_paths
            .iter()
            .any(|p| !inventory.entries.contains_key(p))
        {
            let listing = inventory.listing.clone();
            inventory =
                snapshot_digests(identity, &listing, &extra_paths).map_err(Error::Refused)?;
        }
    }
    finish_verification_inputs(query, identity, &directories, inventory, auth)
}

pub(super) fn derive_verification_identity(
    query: &PolicyQuery<'_>,
    identity: &Identity<'_>,
    computed: &mut ComputedInputs<'_>,
    build_id: &str,
    win_digest: &str,
    tools: &ToolchainIdentity,
    code_index: CodeIndex,
) -> Option<VerificationIdentityReport> {
    let (dirs, auth) = load_authoritative_tree(computed.directories.take()?, true).ok()?;
    let mut v =
        finish_verification_inputs(query, identity, &dirs, computed.inventory.clone(), auth)
            .ok()?;
    let same = v
        .collection_policy
        .parts
        .iter()
        .map(|p| &p.policy)
        .eq(computed.collection_policy.parts.iter().map(|p| &p.policy));
    let alt;
    let v_tools = if same {
        tools
    } else {
        // Restore the pre-toolchain digest so discovery's Rust toolchain never pollutes verification.
        v.inventory.digest = computed.raw_digest.clone();
        alt = scope_toolchain_identity(
            v.collection_policy.parts.iter().map(|p| &p.policy),
            &mut v.inventory,
            code_index,
        )
        .ok()?;
        &alt
    };
    let (evidence_key, decision_key) = hash_keys(build_id, win_digest, &v, v_tools).ok()?;
    Some(VerificationIdentityReport {
        evidence_key,
        decision_key,
        git_head: v.inventory.git_head,
    })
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
    let mut globs: Vec<_> = file_size_limits(usable)
        .map(|limit| {
            (
                limit.source().include().clone(),
                limit.source().exclude().clone(),
            )
        })
        .collect();
    globs.sort();
    globs
}

fn contract_repo(
    directories: &ContractDirectories,
    inventory: &SourceInventory,
    root_bytes: &[u8],
) -> Result<ContractFiles, Error> {
    ContractFiles::from_inventory(
        directories,
        &inventory.canonical_root,
        &inventory.git_head,
        inventory.dirty,
        (NODE_FILE.to_owned(), root_bytes.to_vec()),
    )
    .map_err(Error::Refused)
}

fn resolve_system_policies(
    directories: &ContractDirectories,
    inventory: &SourceInventory,
    auth: &AuthoritativeTree,
) -> Result<Vec<NormalizedPartPolicy>, Error> {
    if auth.parts.is_empty() {
        return Err(Error::contract(
            "the contract tree holds no part: no component directory declares scan or holds an archkeel.toml",
        ));
    }
    let repo = contract_repo(directories, inventory, &auth.root_bytes)?;
    let mut out = Vec::with_capacity(auth.parts.len());
    for (index, part) in auth.parts.iter().enumerate() {
        let collector = prepare_part_err(LanguagePrepared::prepare_part(
            &repo,
            &part.dir,
            part.config_path.as_deref().map(|p| (p, false)),
            part.scan.as_ref().map(scan_tuple),
            index == 0,
            None,
        ))?;
        out.push(NormalizedPartPolicy {
            part_id: part.id.clone(),
            part_dir: part.dir.clone(),
            policy: collector.policy(),
        });
    }
    out.sort_by(|a, b| (&a.part_id, &a.part_dir).cmp(&(&b.part_id, &b.part_dir)));
    Ok(out)
}

fn resolve_single_policy(
    identity: &Identity<'_>,
    directories: &ContractDirectories,
    inventory: &SourceInventory,
    auth: &AuthoritativeTree,
    config_optional: bool,
) -> Result<NormalizedPartPolicy, Error> {
    let config_dir = identity.config.rsplit_once('/').map_or("", |(dir, _)| dir);
    let part_scan = if config_dir.is_empty() {
        auth.root_scan.as_ref()
    } else {
        let index = crate::part::part_at(&auth.parts, config_dir).map_err(Error::contract)?;
        auth.parts.get(index).and_then(|p| p.scan.as_ref())
    };
    let repo = contract_repo(directories, inventory, &auth.root_bytes)?;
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
        Err(PrepareError::Input(refusal)) if config_optional => match map_input_refusal(refusal) {
            Ok(Err(refusal)) | Err(Error::Refused(refusal)) => return Err(Error::Refused(refusal)),
            Err(other) => return Err(other),
            Ok(Ok(_)) => return Err(Error::contract("unexpected preflight success")),
        },
        Err(PrepareError::Input(refusal)) => return Err(Error::Refused(refusal)),
    };
    Ok(NormalizedPartPolicy {
        part_id: String::new(),
        part_dir: config_dir.to_owned(),
        policy: collector.policy(),
    })
}

fn prepare_part_err<T>(result: Result<T, PrepareError>) -> Result<T, Error> {
    result.map_err(|err| match err {
        PrepareError::Input(r) | PrepareError::Configuration { refusal: r, .. } => {
            Error::Refused(r)
        }
    })
}
