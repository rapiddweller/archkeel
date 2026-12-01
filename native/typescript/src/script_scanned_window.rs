// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The window of a scanned write of a global that outside code also provides: one window at the
//! write, with the readers as evidence (AD-2360).

use archkeel_facts::data::GapEffect;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::GapFact;

use crate::script_records::GapRecord;
use crate::script_state::Run;
use crate::source::Span;

impl Run<'_, '_> {
    /// One window for each scanned write of the global, at the write. The readers are evidence.
    pub(crate) fn scanned_writer_windows(
        &mut self,
        name: &str,
        module: &str,
        reader: &str,
    ) -> Vec<(String, GapRecord)> {
        let mut sites: Vec<(String, Span)> = self
            .source_set
            .iter()
            .filter(|(_, written, _)| *written == Some(name))
            .map(|(rel, _, span)| ((*rel).to_owned(), (*span).clone()))
            .collect();
        sites.sort_by(|a, b| (&a.0, a.1.line).cmp(&(&b.0, b.1.line)));
        let mut found = Vec::new();
        for (rel, span) in sites {
            let line = span.line.to_string();
            let id = stable_id(
                "UNKNOWN_GLOBAL_WRITE",
                &[Part::Text(&rel), Part::Text(&line), Part::Text(name)],
            );
            let reason = format!("Script global {name} can be replaced by a scanned write");
            let mut fact = GapFact::resolution(&reason, module);
            if let GapFact::SourceResolutionGap(data) = &mut fact {
                data.runtime_hazard = true;
                data.effect = Some(GapEffect::EveryModule);
                data.file = Some(rel.clone());
                data.line = Some(span.line);
            }
            let cited = self.sink.cite(&rel, &span);
            let mut record =
                GapRecord::unknown(FactId::new(id.clone()), &reason, Some(&cited), module, fact);
            record.evidence_ids.push(EvidenceId::new(reader));
            found.push((id, record));
        }
        found
    }
}
