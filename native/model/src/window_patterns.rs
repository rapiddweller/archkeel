// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Match reviewed entries to observed runtime sites.

use archkeel_contract::window_patterns::{
    OperationWitness, PatternBound, PatternWitness, WindowKind, WindowPattern,
};
use archkeel_facts::data::RuntimeSiteKind;
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::indirect_calls::IndirectSite;

use crate::window_approval::WindowDecision;

pub(crate) fn site_approval(
    site: &archkeel_facts::data::RuntimeSite,
    kind: RuntimeSiteKind,
    count: u32,
    patterns: &[WindowPattern],
) -> Option<WindowDecision> {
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
        let anchor = OperationAnchors::default()
            .next("src/start", "run", write)
            .unwrap();
        let site = RuntimeSite::exact("src/start", "run", anchor, write).unwrap();
        let member =
            json!({"path": site.path, "caller": site.caller, "witness": site.witness, "count": 1});
        let mut raw = json!({
            "id": "P", "premise_id": "P-1", "window_kind": word,
            "bound": {"paths": [site.path]}, "members": [member],
            "decided_by": "agent", "authored_by": "agent", "approved_by": "reviewer",
            "rationale": "Review this exact site."
        });
        raw.sort_all_objects();
        let digest = sha256_hex(&serde_json::to_vec(&raw).unwrap());
        raw["entry_digest"] = json!(digest);
        let pattern: WindowPattern = serde_json::from_value(raw).unwrap();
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
