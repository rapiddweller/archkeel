// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Match reviewed entries to observed runtime sites.

use archkeel_contract::window_patterns::{
    OperationWitness, PatternBound, PatternWitness, WindowKind, WindowPattern,
};
use std::collections::BTreeMap;

use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind, RuntimeWitness};
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::indirect_calls::IndirectSite;

use crate::window_approval::WindowDecision;

type SiteKey<'a> = (RuntimeSiteKind, &'a str, &'a str, &'a str);

/// Count distinct observations before any evidence can match an approval.
#[derive(Default)]
pub(crate) struct SiteMatches<'a> {
    anchors: BTreeMap<SiteKey<'a>, usize>,
    copies: BTreeMap<SiteKey<'a>, usize>,
}

impl<'a> SiteMatches<'a> {
    pub(crate) fn new(sites: impl Iterator<Item = (RuntimeSiteKind, &'a RuntimeSite)>) -> Self {
        let mut matches = Self::default();
        for (kind, site) in sites {
            *matches
                .anchors
                .entry(site_key(site, kind, anchor(&site.witness)))
                .or_default() += 1;
            if let Some(family) = site.operation_family.as_deref() {
                *matches
                    .copies
                    .entry(site_key(site, kind, family))
                    .or_default() += 1;
            }
        }
        matches
    }

    pub(crate) fn bind(
        &self,
        site: &RuntimeSite,
        kind: RuntimeSiteKind,
        patterns: &[WindowPattern],
    ) -> (RuntimeSite, Option<WindowDecision>) {
        let mut reviewed = site.clone();
        reviewed.operation_family = None;
        let Some(copies) = site
            .operation_family
            .as_deref()
            .and_then(|family| self.copies.get(&site_key(site, kind, family)))
        else {
            return (reviewed, None);
        };
        let count = self
            .anchors
            .get(&site_key(site, kind, anchor(&site.witness)));
        let (RuntimeWitness::ExactOperation { anchor, .. }
        | RuntimeWitness::PythonWriter { anchor, .. }) = &mut reviewed.witness;
        // Inserting an identical operation before the reviewed one can take its ordinal.
        *anchor = sha256_hex(format!("{anchor}:{copies}").as_bytes());
        let approval = count
            .filter(|&&count| count == 1)
            .and_then(|_| site_approval(&reviewed, kind, 1, patterns));
        (reviewed, approval)
    }
}

fn anchor(witness: &RuntimeWitness) -> &str {
    match witness {
        RuntimeWitness::ExactOperation { anchor, .. }
        | RuntimeWitness::PythonWriter { anchor, .. } => anchor,
    }
}

fn site_key<'a>(site: &'a RuntimeSite, kind: RuntimeSiteKind, key: &'a str) -> SiteKey<'a> {
    (kind, &site.path, &site.caller, key)
}

pub(crate) fn site_approval(
    site: &archkeel_facts::data::RuntimeSite,
    kind: RuntimeSiteKind,
    count: u32,
    patterns: &[WindowPattern],
) -> Option<WindowDecision> {
    if count != 1 {
        return None;
    }
    let expected = match kind {
        RuntimeSiteKind::DynamicImport => WindowKind::DynamicImport,
        RuntimeSiteKind::PythonRuntime => WindowKind::PythonRuntime,
        RuntimeSiteKind::TypescriptRuntime => WindowKind::TypescriptRuntime,
        RuntimeSiteKind::DartMirror => WindowKind::DartMirror,
        RuntimeSiteKind::DartIsolate => WindowKind::DartIsolate,
        RuntimeSiteKind::RustDispatch => WindowKind::RustDispatch,
        RuntimeSiteKind::PythonImportSystem => WindowKind::PythonImportSystem,
        RuntimeSiteKind::PythonWriter => WindowKind::PythonWriter,
        RuntimeSiteKind::TypescriptOutsideScript => WindowKind::TypescriptOutsideScript,
    };
    let mut entries = patterns
        .iter()
        .filter(|pattern| pattern.window_kind == expected)
        .filter_map(|pattern| {
            let member = pattern.members.iter().find(|member| {
                member.module.is_none() && reviewed_site(member).as_ref() == Some(site)
            })?;
            Some((pattern, member))
        });
    let (Some((entry, member)), None) = (entries.next(), entries.next()) else {
        return None;
    };
    let covers = matches!(&entry.bound, PatternBound::Paths(paths) if paths.contains(&site.path));
    if !covers || !entry.is_approved() || member.count != Some(count) {
        return None;
    }
    Some(WindowDecision {
        premise_id: entry.premise_id().to_owned(),
        decided_by: entry.decided_by,
        authored_by: entry.authored_by,
        approved_by: entry.approved_by.clone(),
        pattern_id: entry.id().to_owned(),
        runtime_site: site.clone(),
        site_kind: kind,
        match_count: count,
    })
}

fn reviewed_site(
    member: &archkeel_contract::window_patterns::PatternMember,
) -> Option<archkeel_facts::data::RuntimeSite> {
    let witness = match &member.witness {
        PatternWitness::Runtime(OperationWitness::ExactOperation { anchor, digest }) => {
            archkeel_facts::data::RuntimeWitness::ExactOperation {
                anchor: anchor.clone(),
                digest: digest.clone(),
            }
        }
        PatternWitness::Runtime(OperationWitness::PythonWriter {
            anchor,
            statement,
            modules,
        }) => archkeel_facts::data::RuntimeWitness::PythonWriter {
            anchor: anchor.clone(),
            statement: statement.clone(),
            modules: modules.clone(),
        },
        PatternWitness::Runtime(OperationWitness::RustDispatch { .. }) => return None,
        PatternWitness::Rust(_) => return None,
    };
    Some(archkeel_facts::data::RuntimeSite {
        path: member.path.clone(),
        caller: member.caller.clone()?,
        witness,
        operation_family: None,
    })
}

/// The stable anchor of an indirect call site.
pub fn indirect_anchor(site: &IndirectSite) -> Option<String> {
    Some(sha256_hex(&serde_json::to_vec(site).ok()?))
}

#[cfg(test)]
#[test]
fn exact_runtime_site_matching_is_shared_by_python_and_typescript() {
    use archkeel_facts::data::{OperationAnchors, RuntimeSite};
    use serde_json::json;

    for (word, kind) in [
        ("python_import_system", RuntimeSiteKind::PythonImportSystem),
        (
            "typescript_outside_script",
            RuntimeSiteKind::TypescriptOutsideScript,
        ),
    ] {
        let write = "write(name)";
        let observe = |anchors: &mut OperationAnchors, instance, evidence| {
            let anchor = anchors.next("src/start", ("run", instance), write).unwrap();
            RuntimeSite::exact("src/start", "run", anchor, evidence).unwrap()
        };
        let mut anchors = OperationAnchors::default();
        let observed = observe(&mut anchors, 1, write);
        let single = SiteMatches::new([(kind, &observed)].into_iter());
        let (site, _) = single.bind(&observed, kind, &[]);
        let pattern = |site: &RuntimeSite| {
            let member = json!({"path": site.path, "caller": site.caller, "witness": site.witness, "count": 1});
            let mut raw = json!({
                "id": "P", "premise_id": "P-1", "window_kind": word,
                "bound": {"paths": [site.path]}, "members": [member],
                "decided_by": "agent", "authored_by": "agent", "approved_by": "reviewer",
                "rationale": "Review this exact site."
            });
            raw.sort_all_objects();
            let digest = sha256_hex(&serde_json::to_vec(&raw).unwrap());
            raw["entry_digest"] = json!(digest);
            serde_json::from_value::<WindowPattern>(raw).unwrap()
        };
        let approved = pattern(&site);
        let copy = observe(&mut anchors, 1, "another effect");
        let copies = SiteMatches::new([(kind, &observed), (kind, &copy)].into_iter());
        assert!(copies
            .bind(&observed, kind, std::slice::from_ref(&approved))
            .1
            .is_none());
        let collision = observe(&mut anchors, 2, "another effect");
        let ambiguous = SiteMatches::new([(kind, &observed), (kind, &collision)].into_iter());
        let (candidate, _) = ambiguous.bind(&observed, kind, &[]);
        assert!(ambiguous
            .bind(&observed, kind, &[pattern(&candidate)])
            .1
            .is_none());
        let pattern = approved;
        assert!(site_approval(&site, kind, 1, std::slice::from_ref(&pattern)).is_some());
        assert!(site_approval(&site, kind, 2, std::slice::from_ref(&pattern)).is_none());
        let other_kind = match kind {
            RuntimeSiteKind::PythonImportSystem => RuntimeSiteKind::TypescriptOutsideScript,
            _ => RuntimeSiteKind::PythonImportSystem,
        };
        assert!(site_approval(&site, other_kind, 1, std::slice::from_ref(&pattern)).is_none());
        assert!(site_approval(&site, kind, 1, &[pattern.clone(), pattern]).is_none());
    }
}
