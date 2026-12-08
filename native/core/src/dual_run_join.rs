// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The further parts of a system run (D1): what each part adds to the one engine and to the rows of the frame.

use super::*;

/// A further part of a system run (D1): its id, the reply of its collector, the settings that its trust decided and
/// what its frame rows need. The primary part is the `Run` itself.
pub(crate) struct ExtraPart {
    pub(crate) id: String,
    pub(crate) namespace: String,
    pub(crate) reply: Ingested,
    pub(crate) trust: Trust,
    pub(crate) roots: Vec<String>,
    pub(crate) snapshot: archkeel_facts::request::Snapshot,
    pub(crate) entry_points: Option<archkeel_facts::data::entry_points::EntryPoints>,
    /// The request that the core derived for this part and the digest of its contract files.
    pub(crate) collect: Collect,
}

/// What the further parts of a system run leave for the frame: the id and snapshot of each, the first reason that a
/// part cannot supply evidence, and the `collect` part of each part's self-test.
#[derive(Default)]
pub(super) struct Joined {
    pub(super) ids: Vec<(String, archkeel_facts::request::Snapshot)>,
    pub(super) gap: Option<String>,
    pub(super) collects: Vec<frame_parts::PartCollect>,
    pub(super) namespaces: Vec<String>,
}

/// The frame rows that the parts of a system add to: one set of rows, each row naming its part.
pub(super) struct Rows<'a> {
    pub(super) explorer: &'a mut Vec<archkeel_report::ExplorerPart>,
    pub(super) locations: &'a mut BTreeMap<String, frame_parts::Location>,
    pub(super) gaps: &'a mut Vec<frame_parts::CollectionGap>,
}

/// Join the further parts of a system run into the engine, add their rows tagged by part, and return the id and
/// snapshot of each part and the first reason that a part cannot supply evidence.
pub(super) fn join_parts(
    engine: &mut Engine,
    others: Vec<ExtraPart>,
    rows: &mut Rows<'_>,
    (input, explorer, door_rules): (&ContractInput, bool, bool),
) -> Result<Joined, String> {
    let mut joined = Joined::default();
    for other in others {
        let settings =
            settings_of(other.trust.settings, input, other.roots).with_door_rules(door_rules);
        let enabled = explorer && other.trust.gap.is_none();
        let facts = (&other.reply.reply().facts, other.reply.linked());
        for mut row in archkeel_report::explorer_parts(Some(facts), enabled, other.entry_points) {
            row.set_part(other.id.clone());
            rows.explorer.push(row);
        }
        for (id, place) in
            collection_frame::locations(Some(&other.reply), &input.path, &input.bytes, &settings)
        {
            match rows.locations.get(&id) {
                None => {
                    rows.locations.insert(id, place);
                }
                Some(known) if *known == place => {}
                Some(_) => return Err(format!("system: the evidence {id} names two places")),
            }
        }
        let (mut gaps, _) = frame_parts::collection_metadata(Some(&other.reply));
        for row in &mut gaps {
            row.part = Some(other.id.clone());
        }
        rows.gaps.append(&mut gaps);
        joined.namespaces.push(other.namespace);
        let named = other
            .trust
            .gap
            .map(|gap| format!("part {}: {gap}", other.id));
        joined.gap = joined.gap.take().or(named);
        joined.collects.push(frame_parts::PartCollect {
            part: other.id.clone(),
            collect: other.collect,
        });
        joined.ids.push((other.id, other.snapshot));
        engine.add_part(other.reply, settings);
    }
    Ok(joined)
}
