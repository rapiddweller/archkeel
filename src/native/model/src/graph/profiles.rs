// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evidence of a system of several profiles: the graph of each profile, the profile of each module, and the
//! authorities that a join of several parts loses (AD-3432). A rule reads the graph of the profiles of the modules
//! that it ranges over (`evidence_under`), never the union, which holds only the topology.

use archkeel_facts::envelope::Facts;
use archkeel_facts::profile_traits::AnalysisCapabilities;
use archkeel_store::Ingested;

use super::{DoorInventory, Graph};
use crate::constructs::Constructs;
use crate::imports::Import;
use crate::ownership::in_scope;
use crate::reason::Reason;
use crate::settings::Settings;

/// An authority that exists only for the part that produced it: a joined graph does not have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authority {
    /// The typed statements of the profile of the linked collector, unless every part states the same ones.
    ProfileLimits,
    /// The compiler's written-site inventory, for a profile that requires it.
    WrittenDoors,
    /// The public module-level items of a part.
    PublicItems,
    /// The construct inventory of a part.
    ConstructEvidence,
    /// The declared trojan horse reach of a part, when a part declared some.
    TrojanHorseReach,
}

impl Authority {
    /// The hold text of a rule that needs this authority from a joined graph.
    pub fn hold(self) -> &'static str {
        match self {
            Authority::ProfileLimits => {
                "authority exists only per part, not joined: profile limits"
            }
            Authority::WrittenDoors => "authority exists only per part, not joined: written doors",
            Authority::PublicItems => "authority exists only per part, not joined: public items",
            Authority::TrojanHorseReach => {
                "authority exists only per part, not joined: declared trojan horse reach"
            }
            Authority::ConstructEvidence => {
                "authority exists only per part, not joined: construct evidence"
            }
        }
    }
}

impl Graph {
    /// Exact imported class identities. A library module or a declared edge alone proves none.
    pub fn imported_standard_types(&self) -> Vec<&'static str> {
        let mut found = std::collections::BTreeSet::new();
        for part in self.evidence_all() {
            if part.linked()
                && part.settings.producer() == crate::settings::Producer::Trusted
                && part.observed.inventory_complete()
                && !part.observed.standard_types.is_empty()
            {
                found.extend(
                    part.imports()
                        .iter()
                        .filter_map(|row| part.standard_type(row)),
                );
            }
        }
        found.into_iter().collect()
    }

    fn standard_type(&self, import: &Import) -> Option<&'static str> {
        use archkeel_facts::envelope::Target;
        if import.declared() || import.relative() || import.call_form() || !import.symbols_known() {
            return None;
        }
        let symbol = import.symbol()?;
        let Target::Builtin { name, .. } = self.observed_target(import)? else {
            return None;
        };
        if name != import.target_module() {
            return None;
        }
        self.observed
            .standard_types
            .get(format!("{name}:{symbol}").as_str())
            .copied()
    }

    /// True for a system of several profiles (the Rust, Python and TypeScript parts of one tree).
    pub fn is_mixed(&self) -> bool {
        !self.profile_graphs.is_empty()
    }

    /// The profiles of the graph: one for a graph of one profile.
    pub fn profile_names(&self) -> Vec<&str> {
        if self.profile_graphs.is_empty() {
            vec![self.settings.profile_name()]
        } else {
            self.profile_graphs
                .iter()
                .map(|graph| graph.settings.profile_name())
                .collect()
        }
    }

    /// The graph that holds the evidence of `profile`: this graph when it has one profile.
    pub fn profile_graph(&self, profile: &str) -> Option<&Graph> {
        if self.profile_graphs.is_empty() {
            return (self.settings.profile_name() == profile).then_some(self);
        }
        self.profile_graphs
            .iter()
            .find(|graph| graph.settings.profile_name() == profile)
    }

    /// The profile of a module of the graph.
    pub fn profile_of(&self, module: &str) -> Option<&str> {
        if self.profile_graphs.is_empty() {
            return self
                .modules
                .iter()
                .any(|(_, row)| row.name() == module)
                .then(|| self.settings.profile_name());
        }
        self.module_profiles.get(module).map(String::as_str)
    }

    /// The graph that holds the evidence of the profile of `module`: this graph when it has one profile, `None` for a
    /// module of no profile of a system of several.
    pub fn evidence_of(&self, module: &str) -> Option<&Graph> {
        if self.profile_graphs.is_empty() {
            return Some(self);
        }
        self.profile_graph(self.module_profiles.get(module)?)
    }

    /// The capabilities of the profile of `module`; the conjunction is not defined across profiles, so a module of no
    /// profile has none.
    pub fn analysis_of(&self, module: &str) -> Option<&AnalysisCapabilities> {
        self.evidence_of(module)
            .map(|graph| graph.observed.analysis())
    }

    /// The graph of each profile: this graph when it has one profile.
    pub fn evidence_all(&self) -> Vec<&Graph> {
        if self.profile_graphs.is_empty() {
            vec![self]
        } else {
            self.profile_graphs.iter().collect()
        }
    }

    /// Include observed module roots for parts scanned without a namespace.
    pub(crate) fn construct_scopes(&self) -> std::collections::BTreeSet<&str> {
        let namespaces = self.settings().namespaces();
        let mut scopes: std::collections::BTreeSet<_> = namespaces
            .iter()
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .collect();
        for (_, module) in self.module_rows() {
            if !namespaces
                .iter()
                .any(|scope| in_scope(module.name(), scope))
            {
                scopes.extend(module.name().split('.').next());
            }
        }
        scopes
    }

    /// The graphs of the profiles of the modules under `prefix`: a rule over a source reads these profiles and no
    /// other. A prefix that holds no module reads every profile, since nothing says which profile it would hold.
    pub fn evidence_under(&self, prefix: &str) -> Vec<&Graph> {
        if self.profile_graphs.is_empty() {
            return vec![self];
        }
        let mut found: Vec<&Graph> = Vec::new();
        let graphs = self
            .module_profiles
            .iter()
            .filter(|(module, _)| in_scope(module, prefix))
            .filter_map(|(_, profile)| self.profile_graph(profile));
        for graph in graphs {
            if found.iter().all(|known| !std::ptr::eq(*known, graph)) {
                found.push(graph);
            }
        }
        if found.is_empty() {
            self.evidence_all()
        } else {
            found
        }
    }

    /// The construct inventory that a rule over the modules under `prefix` reads: the inventory of the one profile of
    /// those modules, or the union of the profiles when they are several. Its flags and capabilities are the
    /// stricter of those profiles, so a profile that the rule does not range over holds nothing back.
    pub fn constructs_under(&self, prefix: &str) -> std::borrow::Cow<'_, Constructs> {
        let evidence = self.evidence_under(prefix);
        match evidence.as_slice() {
            [one] => std::borrow::Cow::Borrowed(&one.constructs),
            many => std::borrow::Cow::Owned(Constructs::joined(
                many.iter().map(|graph| graph.constructs.clone()).collect(),
            )),
        }
    }

    /// True when `holds` is true of the graph of EVERY profile (a capability that the rule needs from all of them).
    pub fn every_profile(&self, holds: impl Fn(&Graph) -> bool) -> bool {
        if self.profile_graphs.is_empty() {
            return holds(self);
        }
        self.profile_graphs.iter().all(holds)
    }

    /// True when `holds` is true of the graph of ANY profile (a requirement that one profile makes).
    pub fn any_profile(&self, holds: impl Fn(&Graph) -> bool) -> bool {
        if self.profile_graphs.is_empty() {
            return holds(self);
        }
        self.profile_graphs.iter().any(holds)
    }

    /// True for the join of several parts: each authority of `Authority` that a part held on its own is then absent.
    pub fn is_joined(&self) -> bool {
        self.joined
    }

    /// True when a joined graph lacks the authority that a rule of its kind needs. A graph of one part never does:
    /// its absences are the ordinary ones of its reply.
    pub fn authority_lost(&self, authority: Authority) -> bool {
        if !self.profile_graphs.is_empty() {
            // A system of several profiles: the authority of a profile is lost only when that profile joined
            // several parts; a profile of one part keeps its own.
            return self
                .profile_graphs
                .iter()
                .any(|graph| graph.authority_lost(authority));
        }
        self.joined
            && match authority {
                Authority::ProfileLimits => self.observed.profile_limits.is_none(),
                Authority::WrittenDoors => self.observed.analysis.written_sites_required,
                Authority::TrojanHorseReach => self.lost_reach,
                Authority::PublicItems => self.published.is_none(),
                Authority::ConstructEvidence => !self.constructs.constructs_measured,
            }
    }

    /// Written entries with a unique binding in their compiler configuration.
    pub fn written_named_uses(
        &self,
    ) -> impl Iterator<Item = (&Import, &archkeel_facts::door::Binding, Option<&str>, bool)> {
        self.written_door_sets().flat_map(DoorInventory::named_uses)
    }

    /// The compiler's written-site inventory of each profile that has one: a profile of one part keeps its own.
    pub fn written_door_sets(&self) -> impl Iterator<Item = &DoorInventory> {
        self.evidence_all()
            .into_iter()
            .filter_map(|graph| graph.written_doors.as_ref())
    }
}

/// The facts of the reply, when the settings of the shell hold for it (AD-372, AD-1116).
pub(super) fn admitted<'a>(reply: &'a Ingested, settings: &Settings) -> Result<&'a Facts, Reason> {
    let facts = &reply.reply().facts;
    let pinned = archkeel_store::standard_library(&facts.validation.standard_library);
    settings
        .check(facts.profile.as_str(), &pinned)
        .map_err(Reason::Refused)?;
    settings
        .bind_roots(&facts.source.scope)
        .map_err(Reason::Refused)?;
    for file in &facts.files {
        settings
            .admits(file.module.as_str(), file.package.as_str())
            .map_err(Reason::Refused)?;
    }
    Ok(facts)
}

/// The profile of each module of a system of several profiles, by module name.
pub(super) fn module_profiles_of(groups: &[Graph]) -> std::collections::BTreeMap<String, String> {
    groups
        .iter()
        .flat_map(|group| {
            let profile = group.settings.profile_name();
            group
                .modules
                .iter()
                .map(move |(_, module)| (module.name().to_owned(), profile.to_owned()))
        })
        .collect()
}
