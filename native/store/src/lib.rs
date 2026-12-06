// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! archkeel-store (AD-346, epic #880 target v2 WP4).
//!
//! The store reads one collector reply through the types of `archkeel-facts`, runs the generic
//! validation once and keeps the records for the model of the core (`ingest_reply`,
//! `ingest_typed`). It also reads the pinned standard library by the key that a reply names.
//!
//! The process, the read-set document and the writer of `architecture.json` for the Python shell
//! are deleted with the Python engine (AD-432).

#![deny(unreachable_pub)]

mod bindings;
mod call_witnesses;
mod decode;
mod features;
mod record_identity;
mod records;
#[cfg(test)]
mod source_tests;
mod standard;
mod stored;
mod validate;
mod validation;
mod view;

#[cfg(test)]
mod construct_tests;

#[cfg(test)]
mod construct_consistency_tests;

use archkeel_facts::envelope::{EvidenceFacts, Facts, ProtocolVersion, Reply, SavedReply};
use archkeel_facts::Section;

pub use crate::standard::{
    sdk_libraries, standard_library, standard_library_at, standard_library_everywhere,
};
use crate::stored::Store;

/// A reply that the store decoded and validated once, for a library of the core (WP6, AD-363).
/// The records stay in their typed form; nothing outside the store can make one.
pub struct Ingested<F = Facts> {
    store: Store<F>,
    linked: bool,
}

impl<F> Ingested<F> {
    /// The typed reply: the model reads its records through the types of `archkeel-facts`.
    pub fn reply(&self) -> &Reply<F> {
        self.store.reply()
    }

    /// True for an in-process producer. Archive claims still need independent binding.
    pub fn linked(&self) -> bool {
        self.linked
    }
}

impl Ingested {
    /// The fixed capabilities of this reply's validated profile.
    pub fn analysis_capabilities(&self) -> archkeel_facts::profile_traits::AnalysisCapabilities {
        self.reply().facts.analysis_capabilities()
    }
}

/// Decode and validate a compressed reply for a library of the core.
pub fn ingest_reply(payload: &[u8], inflate_limit: u64) -> Result<Ingested, String> {
    let mut reply = decode::reply(payload, inflate_limit)?;
    if !reply.protocol_version.is_saved()
        && (reply.facts.written_sites.is_some() || reply.facts.scope_premise.is_some())
    {
        return Err(format!(
            "protocol {} cannot carry saved written-site observations",
            reply.protocol_version.as_str()
        ));
    }
    for candidate in &mut reply.facts.source_call_candidates {
        candidate.trust = archkeel_facts::nested::NavigationTrust::Unverified;
    }
    if let Some(states) = &mut reply.facts.coverage.scope_states {
        if states.source_calls == archkeel_facts::envelope::CollectionState::Complete {
            states.source_calls = archkeel_facts::envelope::CollectionState::Partial;
        }
    }
    validated(reply, false)
}

/// Save observations without granting the resulting reply linked authority.
pub fn save_reply(reply: &Ingested) -> Result<Vec<u8>, String> {
    let saved = SavedReply::new(reply.reply());
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &saved).map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for archkeel_facts::envelope::Facts {}
    impl Sealed for archkeel_facts::envelope::EvidenceFacts {}
}

/// The two closed fact shapes that the Store admits through its typed door.
pub trait StoreFacts: sealed::Sealed {
    /// Validate the shape and links before storing the reply.
    fn admit(&self, version: ProtocolVersion) -> Result<(), String>;
}

impl StoreFacts for Facts {
    fn admit(&self, version: ProtocolVersion) -> Result<(), String> {
        validate::invariants(self)?;
        let names: Vec<&str> = self.sections.iter().map(Section::name).collect();
        validate::envelope(self, &names, version)?;
        validation::check(self)?;
        let index = validate::index(self);
        records::records(self, &index)?;
        records::written_sites(self, &index)?;
        records::signature_type_version(self, version)?;
        call_witnesses::check(self, &index, version)
    }
}

impl StoreFacts for EvidenceFacts {
    fn admit(&self, _version: ProtocolVersion) -> Result<(), String> {
        validate::source(self)
    }
}

/// Validate one typed reply of a collector that runs in the process of the core (AD-406). It is
/// the second front door of the same validation: `validated` runs every check that a decoded
/// reply gets, and nothing else makes an `Ingested`.
pub fn ingest_typed<F: StoreFacts>(reply: Reply<F>) -> Result<Ingested<F>, String> {
    if reply.protocol_version.is_saved() {
        return Err("a saved reply is not a linked collection".to_owned());
    }
    validated(reply, true)
}

/// The one validation of a reply after its decode: the version, the envelope, the registered
/// sets, the records and their bindings. Both front doors (`ingest_reply`, `ingest_typed`) end here.
fn validated<F: StoreFacts>(reply: Reply<F>, linked: bool) -> Result<Ingested<F>, String> {
    reply.facts.admit(reply.protocol_version)?;
    Ok(Ingested {
        store: Store::new(reply),
        linked,
    })
}
