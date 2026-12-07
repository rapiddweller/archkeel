// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the shell tells the core about a run (AD-372): the namespace of the configuration, the
//! profile of the reply and the top-level names of the standard library of that profile.
//!
//! The shell is the only reader of the configuration and owns the table of profiles. The core
//! parses no configuration file and names no language, so it takes these as typed values. It
//! binds them to the reply by a check (`check`, `Model::derive`): the profile must be the profile
//! of the reply, and each module of the reply must lie in the namespace.
//!
//! Slice S4 adds the producer of the reply (AD-344, AD-378): only the host starts the collector,
//! so only the shell knows it. The default is the sound one: a reply of an external collector,
//! which gives no PASS. The producer of the shell is a claim, not evidence (AD-388): the graph
//! trusts a reply only when the shell claims a trusted producer and the reply names the collector
//! of its own profile as its adapter (`bound`). So a caller cannot make the reply of another
//! adapter trusted. The standard library of the shell must lie in the pinned list of the profile
//! of the reply (`archkeel_store::standard_library`): a caller cannot widen it by word.
//!
//! Slice S5 adds the source of the root contract (AD-380): the reference engine cites the
//! contract file in each `layer_order` row (`check/observation.py` `_layer_order_evidence`). The
//! shell reads that file, so it sends its path and bytes; the model binds them to the parsed
//! contract by the digest of the bytes.
//!
//! Slice S7 adds the scan roots of the configuration (AD-384): the cycle receipts and the
//! receipt of `complete_requires` ask whether the roots hold each module file. The shell reads
//! the roots; the core binds them to the reply: the collector writes each root that it scanned in
//! `source.scope` (`root/**` for a directory, else the root), so the roots of the request must
//! be exactly these labels in their order. A caller cannot widen a root by word.

use std::sync::Arc;

use archkeel_contract::BudgetName;
use archkeel_facts::data::file_sizes::FileSizeInventory;

use crate::ownership::in_scope;
use crate::reason::Refusal;

/// The largest number of standard library names that a request can carry.
const STANDARD_LIBRARY_LIMIT: usize = 1024;
/// The longest standard library name in bytes.
const STANDARD_NAME_LIMIT: usize = 128;

/// The settings of one run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// One namespace for a part; the namespaces of all parts for a joined system.
    namespaces: Vec<String>,
    profile: String,
    standard_library: Vec<String>,
    producer: Producer,
    contract_source: Option<ContractSource>,
    roots: Option<Vec<String>>,
    door_rules: bool,
    file_sizes: Arc<FileSizeInventory>,
    /// The declared budgets that a checked baseline compares in this run: each has a value in the file and in the run.
    compared_budgets: Vec<BudgetName>,
}

/// The evidence of the contract file and the digest of the bytes that it cites.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ContractSource {
    evidence: String,
    digest: String,
}

/// Who produced the reply, as the host decides it (`cli/observe.py` `observer_for`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Producer {
    /// A collector that the host does not trust for a PASS: an external command without a
    /// pinned digest, or a producer that the shell does not name.
    #[default]
    External,
    /// The bundled collector, or an external command with a pinned digest.
    Trusted,
}

impl Settings {
    /// The settings of a namespace, the profile that the shell read and its standard library.
    pub fn new(namespace: String, profile: String, standard_library: Vec<String>) -> Self {
        Settings {
            namespaces: vec![namespace],
            profile,
            standard_library,
            producer: Producer::External,
            contract_source: None,
            roots: None,
            door_rules: false,
            file_sizes: Default::default(),
            compared_budgets: Vec::new(),
        }
    }

    /// The same settings with the budgets that the baseline of the run compares (AD-1090). Such a
    /// budget is decided by the comparison, so the profile does not hold the run for it.
    pub fn with_compared_budgets(self, compared_budgets: Vec<BudgetName>) -> Self {
        Settings {
            compared_budgets,
            ..self
        }
    }

    /// The budgets for which the shell supplies a comparison.
    pub fn compared_budgets(&self) -> &[BudgetName] {
        &self.compared_budgets
    }

    /// The linked scan reports windows separately from the door verdict of each rule.
    pub fn with_door_rules(self, door_rules: bool) -> Self {
        Self { door_rules, ..self }
    }

    pub(crate) fn door_rules(&self) -> bool {
        self.door_rules && self.producer == Producer::Trusted
    }

    /// The physical line counts read by the host for each file size rule.
    pub fn with_file_sizes(self, file_sizes: FileSizeInventory) -> Self {
        Self {
            file_sizes: Arc::new(file_sizes),
            ..self
        }
    }

    /// The file counts supplied by the linked scan.
    pub fn file_sizes(&self) -> &FileSizeInventory {
        &self.file_sizes
    }

    /// The same settings with the scan roots of the configuration, in their order.
    pub fn with_roots(self, roots: Vec<String>) -> Self {
        Settings {
            roots: Some(roots),
            ..self
        }
    }

    /// The scan roots, when the shell sent them and they agree with the reply (`Graph::derive`
    /// refuses the settings otherwise).
    pub fn roots(&self) -> Option<&[String]> {
        self.roots.as_deref()
    }

    /// The settings refused by name, unless the scan roots are the scope labels of the reply,
    /// one label for each root and in the same order. Settings without roots bind nothing: a
    /// receipt that needs the roots then names `Part::ScanRoots`.
    pub(crate) fn bind_roots(&self, scope: &[String]) -> Result<(), Refusal> {
        let Some(roots) = &self.roots else {
            return Ok(());
        };
        if !archkeel_facts::request::Scope::matches_labels(roots, scope) {
            return Err(Refusal::ScanRoots);
        }
        Ok(())
    }

    /// The same settings with the path and the bytes of the root contract file. The evidence is
    /// `file_evidence` of `ir/source_records.py:120`: line 1 when the first line holds text after
    /// trailing spaces, else line 0.
    pub fn with_contract_source(self, path: &str, bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let first = text.split(line_break).next().unwrap_or_default();
        let blank = first.trim_end_matches(reference_space).is_empty();
        let (line, end) = if blank { (0, 0) } else { (1, 1) };
        let evidence = archkeel_facts::identity::evidence_id(path, line, end, 0);
        let digest = archkeel_facts::identity::sha256_hex(bytes);
        let contract_source = Some(ContractSource { evidence, digest });
        Settings {
            contract_source,
            ..self
        }
    }

    /// The evidence id of the contract file when its bytes have `digest`, the digest of the
    /// parsed contract. Other bytes or no source give `None`: the reference engine then cites
    /// no file and gives the rule no receipt.
    pub fn contract_evidence(&self, digest: &str) -> Option<&str> {
        self.contract_source
            .as_ref()
            .filter(|source| source.digest == digest)
            .map(|source| source.evidence.as_str())
    }

    /// The same settings with the producer that the shell claims. The graph trusts it only with
    /// the evidence of the reply (`bound`).
    pub fn with_producer(self, producer: Producer) -> Self {
        Settings { producer, ..self }
    }

    /// The producer: the claim of the shell, and in the settings of a graph the producer bound to
    /// the reply (`Graph::derive`).
    pub fn producer(&self) -> Producer {
        self.producer
    }

    /// The settings bound to a reply: a trusted claim holds only when the adapter of the reply is
    /// the collector of its profile. Any other adapter is an external producer.
    pub(crate) fn bound(self, adapter: &str, profile: &str) -> Self {
        let producer = match self.producer {
            Producer::Trusted if adapter == profile => Producer::Trusted,
            Producer::Trusted | Producer::External => Producer::External,
        };
        Settings { producer, ..self }
    }

    /// The settings of a joined system of parts of one profile: the namespaces and the scan roots of ALL parts (a part
    /// without roots leaves the joined run without roots); the producer is trusted only when every part is.
    pub(crate) fn joined(parts: &[&Settings]) -> Option<Settings> {
        let first = parts.first()?;
        let mut namespaces: Vec<String> = Vec::new();
        let mut standard_library: Vec<String> = Vec::new();
        for part in parts {
            let new: Vec<String> = part
                .namespaces
                .iter()
                .filter(|namespace| !namespaces.contains(*namespace))
                .cloned()
                .collect();
            namespaces.extend(new);
            let new: Vec<String> = part
                .standard_library
                .iter()
                .filter(|name| !standard_library.contains(*name))
                .cloned()
                .collect();
            standard_library.extend(new);
        }
        let roots = parts
            .iter()
            .map(|part| part.roots.as_ref())
            .collect::<Option<Vec<_>>>()
            .map(|all| {
                let mut roots: Vec<String> = Vec::new();
                for root in all.into_iter().flatten() {
                    let seen = roots.contains(root);
                    roots.extend((!seen).then(|| root.clone()));
                }
                roots
            });
        let producer = if parts.iter().all(|part| part.producer == Producer::Trusted) {
            Producer::Trusted
        } else {
            Producer::External
        };
        Some(Settings {
            namespaces,
            standard_library,
            roots,
            producer,
            door_rules: parts.iter().all(|part| part.door_rules),
            ..(*first).clone()
        })
    }

    /// The profile that the shell read.
    pub fn profile_name(&self) -> &str {
        &self.profile
    }

    /// The settings of a joined system: the namespaces of ALL its parts.
    #[must_use]
    pub fn with_namespaces(mut self, namespaces: Vec<String>) -> Self {
        self.namespaces = namespaces;
        self
    }

    /// True when `name` lies in the namespace of the run, or in one of the namespaces of the parts of a joined
    /// system. A module that lies in none of them is foreign (a part names no module outside its own namespace).
    pub fn in_namespace(&self, name: &str) -> bool {
        self.namespaces
            .iter()
            .any(|namespace| namespace.is_empty() || in_scope(name, namespace))
    }

    /// True when a namespace of the run is empty (a Python package scanned without a prefix): every resolved-local
    /// import then lies inside.
    pub fn namespace_is_open(&self) -> bool {
        self.namespaces.iter().any(String::is_empty)
    }

    /// True when `root` is a top-level name of the standard library of the profile.
    pub fn standard(&self, root: &str) -> bool {
        self.standard_library.iter().any(|name| name == root)
    }

    /// The settings refused by name, unless they hold for a reply of `profile`, whose pinned
    /// standard library is `pinned`.
    pub(crate) fn check(&self, profile: &str, pinned: &[&str]) -> Result<(), Refusal> {
        if self.profile != profile {
            return Err(Refusal::ProfileMismatch);
        }
        let names = &self.standard_library;
        if names.iter().any(|name| !pinned.contains(&name.as_str())) {
            return Err(Refusal::StandardLibrary(
                "a name outside the pinned standard library of the profile",
            ));
        }
        if names.len() > STANDARD_LIBRARY_LIMIT {
            return Err(Refusal::StandardLibrary("more names than the limit"));
        }
        if names
            .iter()
            .any(|name| name.is_empty() || name.len() > STANDARD_NAME_LIMIT || name.contains('\0'))
        {
            return Err(Refusal::StandardLibrary("an empty, long or NUL name"));
        }
        let mut sorted: Vec<&str> = names.iter().map(String::as_str).collect();
        sorted.sort_unstable();
        if sorted.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(Refusal::StandardLibrary("a duplicate name"));
        }
        Ok(())
    }

    /// The module refused by name, unless it and its package lie in the namespace
    /// (`evaluate_source` raises a protocol error for the same files).
    pub(crate) fn admits(&self, module: &str, package: &str) -> Result<(), Refusal> {
        let import_roots = self.namespace_is_open() && self.roots.is_some();
        let inside = in_scope(module, package)
            && (import_roots
                || self.namespaces.iter().any(|namespace| {
                    in_scope(module, namespace)
                        && (in_scope(package, namespace) || in_scope(namespace, package))
                }));
        if inside {
            Ok(())
        } else {
            Err(Refusal::OutsideNamespace(module.to_owned()))
        }
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;

/// A line break of `str.splitlines` in the reference engine.
fn line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r'
            | '\u{0b}'
            | '\u{0c}'
            | '\u{1c}'
            | '\u{1d}'
            | '\u{1e}'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

/// A space of `str.rstrip` without an argument in the reference engine (`str.isspace`).
fn reference_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}')
}
