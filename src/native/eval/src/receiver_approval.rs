// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Apply one reviewed receiver premise only to the owner's eligible writes.

use super::{
    ApprovalRejection, DecidedBy, Model, RejectedApproval, RuntimeSiteKind, WindowApprovals,
    WindowDecision, WindowReviews,
};
use archkeel_contract::PremiseName;
use archkeel_model::{Producer, WindowComponent};

impl WindowApprovals {
    pub(super) fn review_receivers(&mut self, model: &Model, reviews: Option<&WindowReviews>) {
        let Some(entry) = model
            .contract()
            .declarations()
            .iter()
            .flat_map(|d| d.premises())
            .find(|p| *p.name() == PremiseName::PythonReceiverDiscipline)
        else {
            return;
        };
        let (Some(digest), Some(author), Some(DecidedBy::Architect), Some(login)) = (
            entry.entry_digest(),
            entry.authored_by(),
            entry.decided_by(),
            entry.approved_by(),
        ) else {
            return;
        };
        if model
            .graph()
            .evidence_all()
            .into_iter()
            .any(|g| !g.linked() || g.settings().producer() != Producer::Trusted)
        {
            return;
        }
        let decision = if !entry.digest_matches() {
            Err(ApprovalRejection::DigestChanged)
        } else if let Some(reviewer) = reviews
            .and_then(|r| r.windows.get(digest))
            .and_then(|users| users.get(&login.to_ascii_lowercase()))
        {
            Ok(WindowDecision {
                premise_id: entry.id().as_text().to_owned(),
                pattern_id: entry.id().as_text().to_owned(),
                authored_by: *author,
                decided_by: DecidedBy::Architect,
                approved_by: reviewer.clone(),
            })
        } else {
            Err(ApprovalRejection::HumanAuthorizationMissing)
        };
        for window in model.windows() {
            if window.window_kind != Some(RuntimeSiteKind::PythonWriter)
                || !window
                    .runtime_site
                    .as_ref()
                    .is_some_and(|site| site.receiver_write)
                || self.applied.contains_key(&window.id)
            {
                continue;
            }
            let WindowComponent::Assigned { component_id, .. } = model.window_component(window)
            else {
                continue;
            };
            if !entry.components().iter().any(|id| id == component_id) {
                continue;
            }
            match &decision {
                Ok(grant) => {
                    self.applied.insert(window.id.clone(), grant.clone());
                }
                Err(reason) => {
                    self.rejected
                        .entry(window.id.clone())
                        .or_default()
                        .push(RejectedApproval {
                            approval_id: entry.id().as_text().to_owned(),
                            reason: *reason,
                        })
                }
            }
        }
    }
}

#[test]
fn scoped_review_cannot_accept_a_neighbor_or_a_changed_promise() -> Result<(), String> {
    use archkeel_facts::data::{OperationAnchor, RuntimeSite};
    use archkeel_facts::identity::sha256_hex;
    use archkeel_facts::ids::FactId;
    use archkeel_facts::vocab::ResolutionDimension;
    use archkeel_facts::{GapFact, Record, Section};
    use serde_json::json;
    let mut reply = crate::tests::reply_or_refusal(|_| {})?.reply().clone();
    let mut gaps = Vec::new();
    for (index, id, eligible) in [
        (0, "WINDOW-store", true),
        (2, "WINDOW-other", true),
        (0, "WINDOW-threat", false),
    ] {
        let file = &reply.facts.files[index];
        let source = file.module.as_str();
        let mut gap = GapFact::resolution("a runtime effect", source);
        let GapFact::SourceResolutionGap(data) = &mut gap else {
            return Err("resolution gap".into());
        };
        data.resolution_dimension = Some(ResolutionDimension::Imports);
        data.runtime_hazard = true;
        data.runtime_site_kind = Some(RuntimeSiteKind::PythonWriter);
        let mut site = RuntimeSite::writer(
            file.rel_path.as_str(),
            source,
            OperationAnchor::of(source, id).ok_or("anchor")?,
            id.to_owned(),
            vec![],
        );
        site.receiver_write = eligible;
        data.runtime_site = Some(site);
        let mut record = Record::unknown(FactId::new(id), "runtime effect", None, source, gap);
        record.evidence_ids.push(file.evidence_id.clone());
        gaps.push(record);
    }
    reply.facts.coverage.full_scope = false;
    reply.facts.coverage.gaps.clone_from(&gaps);
    for section in &mut reply.facts.sections {
        if let Section::Unknowns(records) = section {
            records.clone_from(&gaps);
        }
    }
    let ingested = archkeel_store::ingest_typed(reply)?;
    let mut entry = json!({"id":"P","name":"python_receiver_discipline","components":["data"],
        "authored_by":"agent","decided_by":"architect","approved_by":"Reviewer",
        "rationale":"Instance receivers only. No external class changes.","provenance":["design.md"]});
    entry.sort_all_objects();
    let digest = sha256_hex(&serde_json::to_vec(&entry).unwrap());
    entry["entry_digest"] = json!(digest);
    let reviews = WindowReviews::new(
        "a".repeat(40),
        [(digest, ["reviewer".to_owned()].into())].into(),
        Default::default(),
    );
    for (field, replacement) in [
        ("rationale", json!("Changed")),
        ("components", json!(["data", "domain"])),
    ] {
        for stale in [false, true] {
            let mut observed = entry.clone();
            if stale {
                observed[field] = replacement.clone();
            }
            let contract = crate::tests::contract(|nodes| {
                nodes[0].1["declarations"] = json!({"premises":[observed]})
            })
            .ok_or("contract")?;
            let model = crate::tests::derive_model(
                &contract,
                &ingested,
                crate::tests::shop_settings().with_door_rules(true),
            )
            .map_err(|why| why.to_string())?;
            assert!(WindowApprovals::decide(&model, None)
                .get("WINDOW-store")
                .is_none());
            let approvals = WindowApprovals::decide(&model, Some(&reviews));
            assert_eq!(
                approvals.get("WINDOW-store").map(|a| a.premise_id.as_str()),
                (!stale).then_some("P")
            );
            for id in ["WINDOW-threat", "WINDOW-other"] {
                assert!(model.window(id).is_some());
                assert!(approvals.get(id).is_none());
            }
        }
    }
    Ok(())
}
