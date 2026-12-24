// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evidence of a failed rule, copied from its evaluated violation without a second verdict.

use archkeel_eval::{Cited, CycleStep, EvidenceOrigin, RequiresCause, Violation};
use archkeel_model::Model;
use serde::Serialize;

#[path = "refs.rs"]
mod refs;

const OPEN_OUTSIDE: &str = "dependency outside scope in one reading of a name that two ecosystems use; set the rule field `ecosystem` to make the rule exact";
const OPEN_UNDECLARED: &str = "undeclared external dependency in one reading of a name that two ecosystems use; set the rule field `ecosystem` to make the rule exact";

/// One violation row. `source` and `target` are the baseline key (AD-546):
/// for a cycle the sorted members joined by ` -> ` and the first member, as before #1657. That
/// text is no path; `members` and `path` (AD-786) name the set and the closed path of a cycle.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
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
    /// The measured value of a limit violation, with its metric, unit, maximum and scope.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub(super) limit: Option<crate::limit_reading::LimitReading>,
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
    /// Which permission a `complete_requires` violation lacks: the one value of Eval.
    #[serde(skip_serializing_if = "Option::is_none")]
    requires_cause: Option<RequiresCause>,
    /// The contract edit that removes `requires_cause`, carried to `verification.findings`.
    #[serde(skip)]
    fix: Option<String>,
    /// The exact observed symbol or module binding, carried to `verification.findings`.
    #[serde(skip)]
    observed_binding: Option<String>,
    /// The authoritative contract declaration reference, carried to `verification.findings`.
    #[serde(skip)]
    contract_declaration: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum FindingOrigin {
    Observed,
    Declared,
    #[default]
    Unspecified,
}

/// One step of the closed path of a cycle: the importing member, the imported member, the number
/// of imports that make the step and the evidence of the first of them (one import site).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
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
    pub(crate) fn requires_cause(&self) -> Option<&RequiresCause> {
        self.requires_cause.as_ref()
    }
    pub(crate) fn fix(&self) -> Option<&str> {
        self.fix.as_deref()
    }
    pub(crate) fn evidence(&self) -> &[String] {
        &self.evidence
    }
    pub(crate) fn origin(&self) -> serde_json::Value {
        serde_json::to_value(&self.evidence_origin).unwrap_or(serde_json::Value::Null)
    }
    pub(crate) fn observed_binding(&self) -> Option<&str> {
        self.observed_binding.as_deref()
    }
    pub(crate) fn contract_declaration(&self) -> Option<&str> {
        self.contract_declaration.as_deref()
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

fn component_id(model: Option<&Model>, label: &str) -> Option<String> {
    let model = model?;
    let component = model.component_by_id(model.component(label)?)?;
    Some(component.id().as_text().to_owned())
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
        let mut row = Self::observed_fact(
            vec![],
            window.id.clone(),
            None,
            "runtime window is not approved",
            &window.evidence,
        );
        row.window_id = Some(window.id.clone());
        if let archkeel_model::WindowOrigin::Gap { id }
        | archkeel_model::WindowOrigin::DynamicImport { id }
        | archkeel_model::WindowOrigin::PageWrite { id } = &window.origin
        {
            row.fact_ids.push(id.clone());
        }
        row
    }

    pub(crate) fn fixed_runtime_load(load: &archkeel_model::FixedRuntimeLoad) -> Self {
        Self {
            observed_binding: Some(load.target.clone()),
            ..Self::observed_fact(
                vec![load.import_fact_id.as_str().to_owned()],
                load.source.clone(),
                Some(load.target.clone()),
                "write a plain import",
                &load.evidence,
            )
        }
    }

    fn cited(cause: &'static str, cited: &Cited) -> Self {
        let mut row = detail(
            cited.source_module().to_owned(),
            Some(cited.target_module().to_owned()),
            cause,
            cited.evidence(),
        );
        row.possible = cited.possible();
        row.evidence_origin = if cited.possible() {
            FindingOrigin::Declared
        } else {
            FindingOrigin::Observed
        };
        row.fact_ids.extend(cited.import().map(str::to_owned));
        row.source_component = cited.source_component().map(str::to_owned);
        row.target_component = cited.target_component().map(str::to_owned);
        row
    }

    /// The evidence of one differing assessment of a UML target row (AD-494).
    pub(crate) fn uml(diff: &archkeel_eval::UmlDiff) -> Self {
        Self {
            observed_binding: Some(diff.subject.clone()),
            ..detail(
                diff.subject.clone(),
                Some(diff.fact.clone()),
                diff.cause,
                &diff.evidence,
            )
        }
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

    fn signature(row: &archkeel_eval::MismatchedSignature, model: Option<&Model>) -> Self {
        let owner = component_id(model, &row.component).unwrap_or_else(|| row.component.clone());
        let cause = if row.place == "definition" && row.observed == "missing" {
            "declared binding has no observed definition in the scanned module"
        } else {
            "signature text compared (errors are not compared): it differs from the declared signature"
        };
        Self {
            source_component: Some(owner.clone()),
            target_component: Some(owner),
            evidence_origin: FindingOrigin::Observed,
            ..detail(
                format!("{}.{}", row.component, row.operation),
                Some(format!(
                    "{}: declared {}, measured {}",
                    row.place, row.declared, row.observed
                )),
                cause,
                &row.evidence,
            )
        }
    }

    fn layer(layer: &archkeel_eval::Layered, model: Option<&Model>) -> Self {
        Self {
            receipt_id: Some(layer.receipt.clone()),
            source_component: component_id(model, &layer.source_component),
            target_component: component_id(model, &layer.target_component),
            evidence_origin: FindingOrigin::Declared,
            ..detail(
                layer.source_component.clone(),
                Some(layer.target_component.clone()),
                "dependency violates layer order",
                std::slice::from_ref(&layer.evidence),
            )
        }
    }

    fn component_cited(
        cause: &'static str,
        cited: &Cited,
        symbol: Option<&str>,
        [src, dst]: [&str; 2],
        model: Option<&Model>,
    ) -> Self {
        let mut row = Self::cited(cause, cited);
        row.source_component = component_id(model, src);
        row.target_component = component_id(model, dst);
        if let Some(name) = symbol {
            row.target = Some(format!("{}:{name}", cited.target_module()));
        }
        row
    }

    /// A `complete_requires` violation: its typed cause, the text of it and the edit that removes it.
    fn unrequired(
        cause: &RequiresCause,
        cited: &Cited,
        symbol: Option<&str>,
        [src, dst]: [&str; 2],
        model: Option<&Model>,
    ) -> Self {
        Self {
            requires_cause: Some(cause.clone()),
            fix: Some(cause.fix(src, dst)),
            ..Self::component_cited(
                cause.label(),
                cited,
                symbol.filter(|_| cause.has_grant()),
                [src, dst],
                model,
            )
        }
    }

    pub(crate) fn observed_fact(
        fact_ids: Vec<String>,
        source: String,
        target: Option<String>,
        cause: &'static str,
        evidence: &[String],
    ) -> Self {
        Self {
            fact_ids,
            evidence_origin: FindingOrigin::Observed,
            ..detail(source, target, cause, evidence)
        }
    }

    pub(crate) fn file_reading(row: &archkeel_eval::FileReading) -> Self {
        Self {
            id: Some(row.id.clone()),
            limit: Some(row.into()),
            ..Self::observed_fact(vec![], row.path.clone(), None, row.cause, &[])
        }
    }

    pub(crate) fn of(violation: &Violation, model: Option<&Model>) -> Self {
        let mut row = match violation {
            Violation::Limit(row) => Self::file_reading(row),
            Violation::SignatureMismatch(row) => Self::signature(row, model),
            Violation::Forbidden { cited, chain, .. } => Self::forbidden(cited, chain),
            // An open rule (#3055) finds this in one reading of its name: the text names the way out.
            Violation::OutsideScope {
                cited, readings, ..
            } if readings.is_empty() => Self::cited("dependency outside scope", cited),
            Violation::OutsideScope { cited, .. } => Self::cited(OPEN_OUTSIDE, cited),
            Violation::Undeclared {
                cited, readings, ..
            } if readings.is_empty() => Self::cited("undeclared external dependency", cited),
            Violation::Undeclared { cited, .. } => Self::cited(OPEN_UNDECLARED, cited),
            Violation::Peer { cited, .. } => Self::cited("sibling isolation violation", cited),
            Violation::Unrequired {
                cited,
                cause,
                symbol,
                source_component,
                target_component,
                ..
            } => Self::unrequired(
                cause,
                cited,
                symbol.as_deref(),
                [source_component, target_component],
                model,
            ),
            Violation::Unassigned {
                name,
                evidence,
                fact_id,
                ..
            } => Self::observed_fact(
                vec![fact_id.clone()],
                name.clone(),
                None,
                "module has no unique owner",
                std::slice::from_ref(evidence),
            ),
            Violation::NotAllowedChild {
                root,
                child,
                evidence,
                fact_id,
                ..
            } => Self::observed_fact(
                vec![fact_id.clone()],
                root.clone(),
                Some(child.clone()),
                "child outside root layout",
                std::slice::from_ref(evidence),
            ),
            Violation::OuterLayer(layer) => Self::layer(layer, model),
            Violation::Cycle(cycle) => Self::cycle(cycle),
            Violation::Construct(row) => Self {
                provenance: row.provenance.clone(),
                ..Self::observed_fact(
                    row.facts.clone(),
                    format!("{} ({})", row.owner, row.construct),
                    None,
                    "forbidden construct",
                    &row.evidence,
                )
            },
            // AD-670: the source is the module, the target the item in the form `module:name`.
            Violation::UnusedPublic(row) => Self::observed_fact(
                vec![row.fact_id.as_str().to_owned()],
                row.module.clone(),
                Some(format!("{}:{}", row.module, row.name)),
                "public name that no other component uses",
                &row.evidence,
            ),
            // AD-428: the target names the imported symbol in the selector form `module:name`.
            Violation::PrivateImport {
                cited,
                symbol,
                source_component,
                target_component,
                ..
            } => Self::component_cited(
                "missing provider publication",
                cited,
                symbol.as_deref(),
                [source_component, target_component],
                model,
            ),
            // AD-608: the target is the published name in the selector form `module:name`.
            Violation::Publication(found) => Self {
                target: Some(format!("{}:{}", found.cited.source_module(), found.name)),
                source_component: component_id(model, &found.component),
                ..Self::cited("publication outside the public interface", &found.cited)
            },
        };
        row.id = Some(violation.id().to_owned());
        (row.observed_binding, row.contract_declaration) = refs::of(
            violation,
            row.source_component.as_deref(),
            row.target_component.as_deref(),
        );
        row
    }

    pub(crate) fn fact_ids(&self) -> &[String] {
        &self.fact_ids
    }

    pub(crate) fn cited_facts(&self) -> impl Iterator<Item = &str> {
        self.fact_ids
            .iter()
            .chain(self.path.iter().flatten().flat_map(|step| &step.fact_ids))
            .map(String::as_str)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/violation/tests.rs"]
mod tests;
