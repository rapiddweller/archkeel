// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evidence of a failed rule, copied from its evaluated violation without a second verdict.

use archkeel_eval::{Cited, CycleStep, EvidenceOrigin, Violation};
use serde::Serialize;

/// One violation row. `source` and `target` are the baseline key (AD-546):
/// for a cycle the sorted members joined by ` -> ` and the first member, as before #1657. That
/// text is no path; `members` and `path` (AD-786) name the set and the closed path of a cycle.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(crate) struct ViolationDetail {
    /// Eval's ID. Some built-in and UML results carry observations without a violation record.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    fact_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    provenance: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    receipt_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) window_id: Option<String>,
    pub(super) source_component: Option<String>,
    target_component: Option<String>,
    evidence_origin: FindingOrigin,
    source: String,
    target: Option<String>,
    cause: &'static str,
    evidence: Vec<String>,
    /// The physical line count of a file size violation.
    #[serde(skip_serializing_if = "Option::is_none")]
    line_count: Option<u64>,
    /// True for a possible dependency supplied by a declaration.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    possible: bool,
    /// The members of a cycle, sorted: a set without order.
    #[serde(skip_serializing_if = "Option::is_none")]
    members: Option<Vec<String>>,
    /// The closed path of a cycle in import order (AD-484): each step imports the next, and the
    /// last step ends at the first member. Empty only when the members have no closed path.
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<Vec<PathStep>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum FindingOrigin {
    Observed,
    Declared,
    #[default]
    Unspecified,
}

/// One step of the closed path of a cycle: the importing member, the imported member, the number
/// of imports that make the step and the evidence of the first of them (one import site).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(crate) struct PathStep {
    from: String,
    to: String,
    imports: usize,
    evidence: Option<String>,
    fact_ids: Vec<String>,
    evidence_ids: Vec<String>,
    source_component: Option<String>,
    target_component: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    possible: bool,
}

impl ViolationDetail {
    pub(crate) fn members(&self) -> Option<&[String]> {
        self.members.as_deref()
    }
    pub(crate) fn steps(&self) -> &[PathStep] {
        self.path.as_deref().unwrap_or_default()
    }
    pub(crate) fn window_id(&self) -> Option<&str> {
        self.window_id.as_deref()
    }
    pub(crate) fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }
    pub(crate) fn components(&self) -> (Option<&str>, Option<&str>) {
        (
            self.source_component.as_deref(),
            self.target_component.as_deref(),
        )
    }
    pub(crate) fn ends(&self) -> (&str, Option<&str>) {
        (&self.source, self.target.as_deref())
    }
    pub(crate) fn cause(&self) -> &'static str {
        self.cause
    }
    pub(crate) fn evidence(&self) -> &[String] {
        &self.evidence
    }
    pub(crate) fn origin(&self) -> serde_json::Value {
        serde_json::to_value(&self.evidence_origin).unwrap_or(serde_json::Value::Null)
    }
}

impl PathStep {
    pub(crate) fn parts(&self) -> (&str, &str, usize, &[String], bool) {
        (
            &self.from,
            &self.to,
            self.imports,
            &self.evidence_ids,
            self.possible,
        )
    }

    fn of(step: &CycleStep) -> Self {
        Self {
            from: step.from.clone(),
            to: step.to.clone(),
            imports: Vec::len(&step.imports),
            evidence: step.evidence.first().cloned(),
            fact_ids: step.imports.clone(),
            evidence_ids: step.evidence.clone(),
            source_component: step.from_component.clone(),
            target_component: step.to_component.clone(),
            possible: step.possible,
        }
    }
}

/// One detail without a cycle: the shared shape of the arms of `ViolationDetail::of`.
fn detail(
    source: String,
    target: Option<String>,
    cause: &'static str,
    evidence: &[String],
) -> ViolationDetail {
    ViolationDetail {
        source,
        target,
        cause,
        evidence: evidence.to_vec(),
        ..ViolationDetail::default()
    }
}

impl ViolationDetail {
    pub(crate) fn unapproved_window(window: &archkeel_model::Window) -> Self {
        let mut row = detail(
            window.id.clone(),
            None,
            "runtime window is not approved",
            &window.evidence,
        );
        row.window_id = Some(window.id.clone());
        row.evidence_origin = FindingOrigin::Observed;
        match &window.origin {
            archkeel_model::WindowOrigin::Gap { id }
            | archkeel_model::WindowOrigin::DynamicImport { id }
            | archkeel_model::WindowOrigin::PageWrite { id } => row.fact_ids.push(id.clone()),
            archkeel_model::WindowOrigin::IndirectCall { .. } => {}
        }
        row
    }

    pub(crate) fn fixed_runtime_load(load: &archkeel_model::FixedRuntimeLoad) -> Self {
        Self {
            fact_ids: vec![load.import_fact_id.as_str().to_owned()],
            evidence_origin: FindingOrigin::Observed,
            ..detail(
                load.source.clone(),
                Some(load.target.clone()),
                "write a plain import",
                &load.evidence,
            )
        }
    }

    pub(crate) fn source(&self) -> &str {
        &self.source
    }

    pub(crate) fn target(&self) -> Option<&str> {
        self.target.as_deref()
    }

    fn cited(cause: &'static str, cited: &Cited) -> Self {
        let mut row = detail(
            cited.source_module.clone(),
            Some(cited.target_module.clone()),
            cause,
            &cited.evidence,
        );
        row.possible = cited.possible;
        row.evidence_origin = if cited.possible {
            FindingOrigin::Declared
        } else {
            FindingOrigin::Observed
        };
        row.fact_ids.push(cited.import.clone());
        row.source_component = cited.source_component.clone();
        row.target_component = cited.target_component.clone();
        row
    }

    /// The evidence of one differing assessment of a UML target row (AD-494).
    pub(crate) fn uml(diff: &archkeel_eval::UmlDiff) -> Self {
        detail(
            diff.subject.clone(),
            Some(diff.fact.clone()),
            diff.cause,
            &diff.evidence,
        )
    }

    /// A direct import, or an indirect chain (AD-1085): `cited` holds its two ends, which the
    /// baseline reads, and `path` holds each hop with its import site.
    fn forbidden(cited: &Cited, chain: &[CycleStep]) -> Self {
        if chain.is_empty() {
            return Self::cited("forbidden dependency", cited);
        }
        Self {
            path: Some(chain.iter().map(PathStep::of).collect()),
            ..Self::cited("indirect forbidden dependency", cited)
        }
    }

    fn cycle(cycle: &archkeel_eval::Cyclic) -> Self {
        Self {
            source: cycle.members.join(" -> "),
            target: cycle.members.first().cloned(),
            cause: "dependency cycle",
            evidence: cycle.evidence.clone(),
            fact_ids: cycle.facts.clone(),
            evidence_origin: match cycle.evidence_origin() {
                EvidenceOrigin::Observed => FindingOrigin::Observed,
                EvidenceOrigin::Declared => FindingOrigin::Declared,
                EvidenceOrigin::Unspecified => FindingOrigin::Unspecified,
            },
            possible: IntoIterator::into_iter(&cycle.path).any(|step| step.possible),
            members: Some(cycle.members.clone()),
            path: Some(
                IntoIterator::into_iter(&cycle.path)
                    .map(PathStep::of)
                    .collect(),
            ),
            ..Self::default()
        }
    }

    fn outside_root(root: &str, child: &str, evidence: &String) -> Self {
        detail(
            root.to_owned(),
            Some(child.to_owned()),
            "child outside root layout",
            std::slice::from_ref(evidence),
        )
    }

    fn signature(row: &archkeel_eval::MismatchedSignature) -> Self {
        Self {
            evidence_origin: FindingOrigin::Observed,
            ..detail(
                format!("{}.{}", row.component, row.operation),
                Some(format!(
                    "{}: declared {}, measured {}",
                    row.place, row.declared, row.observed
                )),
                "Python signature text compared (errors are not compared): it differs from the declared signature",
                &row.evidence,
            )
        }
    }

    fn file_size(path: &str, lines: u64) -> Self {
        Self {
            line_count: Some(lines),
            evidence_origin: FindingOrigin::Observed,
            ..detail(path.to_owned(), None, "file exceeds its line limit", &[])
        }
    }

    fn layer(
        layer: &archkeel_eval::Layered,
        component_id: impl Fn(&str) -> Option<String>,
    ) -> Self {
        Self {
            receipt_id: Some(layer.receipt.clone()),
            source_component: component_id(&layer.source_component),
            target_component: component_id(&layer.target_component),
            evidence_origin: FindingOrigin::Declared,
            provenance: layer.provenance.clone(),
            ..detail(
                layer.source_component.clone(),
                Some(layer.target_component.clone()),
                "dependency violates layer order",
                std::slice::from_ref(&layer.evidence),
            )
        }
    }

    pub(crate) fn of(violation: &Violation, component_id: impl Fn(&str) -> Option<String>) -> Self {
        let mut row = match violation {
            Violation::FileSize(row) => Self::file_size(&row.path, row.lines),
            Violation::SignatureMismatch(row) => Self::signature(row),
            Violation::Forbidden { cited, chain, .. } => Self::forbidden(cited, chain),
            Violation::OutsideScope { cited, .. } => Self::cited("dependency outside scope", cited),
            Violation::Undeclared { cited, .. } => {
                Self::cited("undeclared external dependency", cited)
            }
            Violation::Peer { cited, .. } => Self::cited("sibling isolation violation", cited),
            Violation::Unrequired {
                cited,
                has_grant,
                symbol,
                source_component,
                target_component,
                ..
            } => {
                let mut row = Self::cited(Violation::requires_cause(*has_grant), cited);
                row.source_component = component_id(source_component);
                row.target_component = component_id(target_component);
                if let (true, Some(name)) = (*has_grant, symbol) {
                    row.target = Some(format!("{}:{name}", cited.target_module));
                }
                row
            }
            Violation::Unassigned {
                name,
                evidence,
                fact_id,
                ..
            } => Self {
                fact_ids: vec![fact_id.clone()],
                evidence_origin: FindingOrigin::Observed,
                ..detail(
                    name.clone(),
                    None,
                    "module has no unique owner",
                    std::slice::from_ref(evidence),
                )
            },
            Violation::NotAllowedChild {
                root,
                child,
                evidence,
                fact_id,
                ..
            } => Self {
                fact_ids: vec![fact_id.clone()],
                evidence_origin: FindingOrigin::Observed,
                ..Self::outside_root(root, child, evidence)
            },
            Violation::OuterLayer(layer) => Self::layer(layer, component_id),
            Violation::Cycle(cycle) => Self::cycle(cycle),
            Violation::Construct(row) => Self {
                fact_ids: row.facts.clone(),
                provenance: row.provenance.clone(),
                evidence_origin: FindingOrigin::Observed,
                ..detail(
                    format!("{} ({})", row.owner, row.construct),
                    None,
                    "forbidden construct",
                    &row.evidence,
                )
            },
            // AD-670: the source is the module, the target the item in the form `module:name`.
            Violation::UnusedPublic(row) => Self {
                fact_ids: vec![row.fact_id.as_str().to_owned()],
                evidence_origin: FindingOrigin::Observed,
                ..detail(
                    row.module.clone(),
                    Some(format!("{}:{}", row.module, row.name)),
                    "public name that no other component uses",
                    &row.evidence,
                )
            },
            // AD-428: the target names the imported symbol in the selector form `module:name`.
            Violation::PrivateImport {
                cited,
                symbol,
                source_component,
                target_component,
                ..
            } => {
                let mut row = Self::cited("missing provider publication", cited);
                row.source_component = component_id(source_component);
                row.target_component = component_id(target_component);
                if let Some(name) = symbol {
                    row.target = Some(format!("{}:{name}", cited.target_module));
                }
                row
            }
            // AD-608: the target is the published name in the selector form `module:name`.
            Violation::Publication(found) => Self {
                target: Some(format!("{}:{}", found.cited.source_module, found.name)),
                source_component: component_id(&found.component),
                ..Self::cited("publication outside the public interface", &found.cited)
            },
        };
        row.id = Some(violation.id().to_owned());
        row
    }

    pub(crate) fn cited_facts(&self) -> impl Iterator<Item = &str> {
        self.fact_ids
            .iter()
            .chain(self.path.iter().flatten().flat_map(|step| &step.fact_ids))
            .map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private_import(symbol: Option<&str>) -> Violation {
        Violation::PrivateImport {
            id: "VIO-1".to_owned(),
            rule: "INTERFACE".to_owned(),
            cited: Cited {
                possible: false,
                import: "IMP-1".to_owned(),
                source_module: "app.client".to_owned(),
                target_module: "app.impl".to_owned(),
                source_component: Some("COMP-CLIENT".to_owned()),
                target_component: Some("COMP-SERVICE".to_owned()),
                evidence: vec!["EVD-1".to_owned()],
            },
            symbol: symbol.map(str::to_owned),
            source_component: "COMP-CLIENT".to_owned(),
            target_component: "COMP-SERVICE".to_owned(),
        }
    }

    fn step(from: &str, to: &str, evidence: &[&str]) -> archkeel_eval::CycleStep {
        archkeel_eval::CycleStep {
            possible: false,
            from: from.to_owned(),
            to: to.to_owned(),
            from_component: None,
            to_component: None,
            imports: evidence.iter().map(|e| format!("IMP-{e}")).collect(),
            evidence: evidence.iter().map(|e| (*e).to_owned()).collect(),
        }
    }

    /// #1657, the shape of pydantic-core: the sorted members are no path (no import
    /// `argument_markers -> build_tools`). The row keeps the sorted set as its baseline identity
    /// and gives the closed path in import order, with one import site for each step.
    #[test]
    fn a_cycle_names_its_closed_path_in_import_order_and_its_sorted_members() {
        let members = ["argument_markers", "build_tools", "root", "tools"].map(str::to_owned);
        let cycle = archkeel_eval::Cyclic {
            id: "VIO-C".to_owned(),
            rule: "NO-CYCLES".to_owned(),
            members: members.to_vec(),
            facts: ["IMP-E1", "IMP-E2", "IMP-E3", "IMP-E4"]
                .map(str::to_owned)
                .to_vec(),
            evidence: ["E1", "E2", "E3", "E4"].map(str::to_owned).to_vec(),
            edges: None,
            path: vec![
                step("argument_markers", "tools", &["E3"]),
                step("tools", "root", &["E4", "E2"]),
                step("root", "argument_markers", &["E1"]),
            ],
        };
        let detail = ViolationDetail::of(&Violation::Cycle(Box::new(cycle)), |_| None);
        assert_eq!(
            detail.source,
            "argument_markers -> build_tools -> root -> tools"
        );
        assert_eq!(detail.target.as_deref(), Some("argument_markers"));
        assert_eq!(detail.evidence_origin, FindingOrigin::Observed);
        assert_eq!(detail.members.as_deref(), Some(&members[..]));
        let path: Vec<(&str, &str, Option<&str>, usize)> = detail
            .path
            .iter()
            .flatten()
            .map(|s| {
                (
                    s.from.as_str(),
                    s.to.as_str(),
                    s.evidence.as_deref(),
                    s.imports,
                )
            })
            .collect();
        assert_eq!(
            path,
            [
                ("argument_markers", "tools", Some("E3"), 1),
                ("tools", "root", Some("E4"), 2),
                ("root", "argument_markers", Some("E1"), 1),
            ]
        );
        assert!(ViolationDetail::of(&private_import(None), |_| None)
            .path
            .is_none());
    }

    #[test]
    fn a_private_import_names_its_source_target_symbol_and_evidence() {
        let named = ViolationDetail::of(&private_import(Some("Secret")), |label| {
            Some(label.to_owned())
        });
        assert_eq!(named.id.as_deref(), Some("VIO-1"));
        assert_eq!(named.fact_ids, ["IMP-1"]);
        assert_eq!(named.source, "app.client");
        assert_eq!(named.target.as_deref(), Some("app.impl:Secret"));
        assert_eq!(named.cause, "missing provider publication");
        assert_eq!(named.evidence, ["EVD-1"]);
        let module = ViolationDetail::of(&private_import(None), |_| None);
        assert_eq!(module.target.as_deref(), Some("app.impl"));
    }
}
