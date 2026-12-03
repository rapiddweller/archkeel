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
        RuntimeSiteKind::TypeScriptOutsideScript => WindowKind::TypescriptOutsideScript,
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
        PatternWitness::Runtime(OperationWitness::PythonOperation {
            operation,
            statement,
        }) => archkeel_facts::data::RuntimeWitness::PythonOperation {
            operation: operation.clone(),
            statement: statement.clone(),
        },
        PatternWitness::Runtime(OperationWitness::PythonWriter {
            site_id,
            statement,
            modules,
        }) => archkeel_facts::data::RuntimeWitness::PythonWriter {
            site_id: site_id.clone(),
            statement: statement.clone(),
            modules: modules.clone(),
        },
        PatternWitness::Runtime(OperationWitness::GlobalNames(names)) => {
            archkeel_facts::data::RuntimeWitness::GlobalNames(names.clone())
        }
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
    use archkeel_facts::data::{RuntimeSite, RuntimeWitness};
    use serde_json::json;

    for (word, kind, witness) in [
        (
            "python_import_system",
            RuntimeSiteKind::PythonImportSystem,
            RuntimeWitness::PythonOperation {
                operation: "sys.path.append".to_owned(),
                statement: "append".to_owned(),
            },
        ),
        (
            "typescript_outside_script",
            RuntimeSiteKind::TypeScriptOutsideScript,
            RuntimeWitness::GlobalNames(vec!["name".to_owned()]),
        ),
    ] {
        let site = RuntimeSite {
            path: "src/start".to_owned(),
            caller: "run".to_owned(),
            witness,
        };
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
            RuntimeSiteKind::PythonImportSystem => RuntimeSiteKind::TypeScriptOutsideScript,
            _ => RuntimeSiteKind::PythonImportSystem,
        };
        assert!(site_approval(&site, other_kind, 1, std::slice::from_ref(&pattern)).is_none());
        assert!(site_approval(&site, kind, 1, &[pattern.clone(), pattern]).is_none());
    }
}
