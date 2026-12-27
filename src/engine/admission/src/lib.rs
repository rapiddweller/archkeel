// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! archkeel-admission (AD-346, epic #880 target v2 WP4).
//!
//! Admission reads one collector reply through the types of `archkeel-facts`, runs the generic
//! validation once and keeps the records for the model of the core (`ingest_reply`,
//! `ingest_typed`). It also reads the pinned standard library by the key that a reply names.
//!
//! The process, the read-set document and the writer of `architecture.json` for the Python shell
//! are deleted with the Python engine (AD-432).

#![deny(unreachable_pub)]

mod bindings;
mod call_witnesses;
mod decode;
mod record_identity;
mod records;
#[cfg(test)]
#[path = "../tests/unit/source_tests.rs"]
mod source_tests;
mod standard;
mod stored;
mod validate;
mod validation;
mod view;

#[cfg(test)]
#[path = "../tests/unit/construct_tests.rs"]
mod construct_tests;

#[cfg(test)]
#[path = "../tests/unit/construct_consistency_tests.rs"]
mod construct_consistency_tests;

use archkeel_facts::envelope::{EvidenceFacts, Facts, Reply};

pub use crate::standard::{sdk_libraries, standard_library_at, standard_library_everywhere};

/// A reply that Admission decoded and validated once, for a library of the core (WP6, AD-363).
/// The records stay in their typed form; nothing outside Admission can make one.
pub struct Ingested<F = Facts> {
    reply: Reply<F>,
    linked: bool,
}

impl<F> Ingested<F> {
    /// The typed reply: the model reads its records through the types of `archkeel-facts`.
    pub fn reply(&self) -> &Reply<F> {
        &self.reply
    }

    /// Borrow the facts that passed admission, without exposing the wire envelope.
    pub fn facts(&self) -> &F {
        self.reply().observations()
    }

    /// True for an in-process producer. Archive claims still need independent binding.
    pub fn linked(&self) -> bool {
        self.linked
    }
}

impl Ingested {
    /// Bind the allowed names to the owner of the admitted reply.
    pub fn standard_library(&self) -> Vec<&'static str> {
        standard::standard_library(&self.facts().validation.standard_library)
    }

    /// Keep observations and their origin together for projections that depend on trust.
    pub fn facts_with_origin(&self) -> (&Facts, bool) {
        (self.facts(), self.linked())
    }

    /// The fixed capabilities of this reply's validated profile.
    pub fn analysis_capabilities(&self) -> archkeel_facts::profile_traits::AnalysisCapabilities {
        self.facts().analysis_capabilities()
    }
}

/// Decode and validate a compressed reply for a library of the core.
pub fn ingest_reply(payload: &[u8], inflate_limit: u64) -> Result<Ingested, String> {
    let mut reply = decode::reply(payload, inflate_limit)?;
    // A decoded reply is a collector wire reply: only a collector in this process states them.
    let collection = reply.collection_mut();
    if collection.written_sites.is_some() || collection.scope_premise.is_some() {
        return Err(format!(
            "protocol {} cannot carry written-site observations in a decoded reply",
            reply.protocol_version.as_str()
        ));
    }
    for candidate in &mut collection.source_call_candidates {
        candidate.trust = archkeel_facts::nested::NavigationTrust::Unverified;
    }
    if let Some(states) = &mut collection.coverage.scope_states {
        if states.source_calls == archkeel_facts::envelope::CollectionState::Complete {
            states.source_calls = archkeel_facts::envelope::CollectionState::Partial;
        }
    }
    validated(reply, false)
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for archkeel_facts::envelope::Facts {}
    impl Sealed for archkeel_facts::envelope::EvidenceFacts {}
}

/// The two fact shapes that Admission accepts in a typed reply.
pub trait AdmittedFacts: sealed::Sealed {
    /// Validate the shape and links before admitting the reply.
    fn admit(&self) -> Result<(), String>;
}

impl AdmittedFacts for Facts {
    fn admit(&self) -> Result<(), String> {
        validate::invariants(self)?;
        let index = validate::envelope(self)?;
        validation::check(self)?;
        records::records(self, &index)?;
        records::written_sites(self, &index)?;
        records::limitations(self, &index)?;
        call_witnesses::check(self, &index)
    }
}

impl AdmittedFacts for EvidenceFacts {
    fn admit(&self) -> Result<(), String> {
        validate::source(self)
    }
}

/// Validate one typed reply of a collector that runs in the process of the core (AD-406). It is
/// the second front door of the same validation: `validated` runs every check that a decoded
/// reply gets, and nothing else makes an `Ingested`.
pub fn ingest_typed<F: AdmittedFacts>(reply: Reply<F>) -> Result<Ingested<F>, String> {
    validated(reply, true)
}

/// The one validation of a reply after its decode: the version, the envelope, the registered
/// sets, the records and their bindings. Both front doors (`ingest_reply`, `ingest_typed`) end here.
fn validated<F: AdmittedFacts>(reply: Reply<F>, linked: bool) -> Result<Ingested<F>, String> {
    reply.observations().admit()?;
    Ok(Ingested { reply, linked })
}
