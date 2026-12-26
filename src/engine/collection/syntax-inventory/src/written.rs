// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written facts of one file that the link step reads: its types, members, imports and calls.
use super::declaration::{CallForm, Declaration, Modifiers, Parameters};
use archkeel_facts::envelope::Evidence;
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::vocab::ClassKind;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// A written call, kept until the declarations of every file of the part are known.
pub(super) struct Pending {
    pub(super) name: String,
    pub(super) caller: Option<usize>,
    pub(super) site: Range<usize>,
    pub(super) evidence: Evidence,
    /// The published caller: its id and qualified name.
    pub(super) published: Option<(FactId, String)>,
    pub(super) form: Option<CallForm>,
    /// The written `T` of `T.m(...)`, or the written type of `x` in `x.m(...)`.
    pub(super) receiver: Option<String>,
    /// The site of that written name.
    pub(super) written: Option<Evidence>,
}

pub(super) struct Type {
    pub(super) id: FactId,
    pub(super) name: String,
    pub(super) outer: Option<usize>,
    /// `None`: an implicit supertype that no scanned declaration shows.
    pub(super) supertypes: Option<Vec<String>>,
    pub(super) implicit_constructor: bool,
    /// Methods without a written declaration: record component accessors.
    pub(super) accessors: BTreeSet<String>,
    pub(super) interface: bool,
    /// The site of each written supertype, in the order of `supertypes`.
    pub(super) supertype_sites: Vec<Evidence>,
}

pub(super) struct Member {
    /// The offsets of its written name and of the name of its type.
    pub(super) at: usize,
    pub(super) owner: usize,
    pub(super) name: String,
    pub(super) parameters: Option<Parameters>,
    pub(super) modifiers: Option<Modifiers>,
    pub(super) constructor: bool,
    pub(super) id: FactId,
    pub(super) qualified: String,
    pub(super) evidence: EvidenceId,
}

/// The published types, members, single-type imports and written calls of one file.
#[derive(Default)]
pub(super) struct File {
    pub(super) path: String,
    pub(super) module: String,
    /// Types by the offset of their name.
    pub(super) types: BTreeMap<usize, Type>,
    pub(super) members: Vec<Member>,
    /// Single-type imports by simple name. `None`: two imports write the same simple name.
    pub(super) imports: BTreeMap<String, Option<(String, EvidenceId)>>,
    /// Names that can hide a type: variables, parameters, type parameters and local types.
    pub(super) hidden: BTreeSet<String>,
    /// A static import on demand can bring a field that hides a type in `T.m()`.
    pub(super) static_on_demand: bool,
    /// A type import on demand can bring a type that hides a package name.
    pub(super) on_demand: bool,
    /// The types written in full, until every name of the file is known.
    pub(super) qualified: Vec<(String, Evidence)>,
    /// Single static imports by member name: the written type and the import site.
    pub(super) static_imports: BTreeMap<String, Vec<(String, Evidence)>>,
    /// An escape, a CR or parser recovery can hide a declaration of this file.
    pub(super) incomplete: bool,
    pub(super) pending: Vec<Pending>,
}

impl File {
    /// Keep a single-type import by its simple name.
    pub(super) fn import(&mut self, written: &str, site: &EvidenceId) {
        let simple = written
            .rsplit('.')
            .next()
            .unwrap_or(written)
            .trim()
            .to_owned();
        // Two imports of one simple name do not compile; neither decides it.
        self.imports
            .entry(simple)
            .and_modify(|import| *import = None)
            .or_insert(Some((written.to_owned(), site.clone())));
    }

    /// Keep a written name that publishes no symbol. False if `site` is another declaration.
    pub(super) fn keep(
        &mut self,
        site: &Declaration,
        name: &str,
        evidence: impl Fn() -> Result<Evidence, String>,
    ) -> Result<bool, String> {
        match site {
            Declaration::HiddenName(_) => {
                self.hidden.insert(name.to_owned());
            }
            Declaration::StaticImportOnDemand(_) => self.static_on_demand = true,
            Declaration::ImportOnDemand(_) => self.on_demand = true,
            Declaration::StaticImport(_) => self.static_import(name, evidence()?),
            Declaration::QualifiedType(_) => self.qualified.push((name.to_owned(), evidence()?)),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Whether a name of this file can hide the package that starts the written path (JLS 6.4.2).
    /// An incomplete file can hide such a name, or the path itself can be part of a comment.
    pub(super) fn hides_package(&self, written: &str) -> bool {
        let first = written.split('.').next().unwrap_or(written);
        self.incomplete
            || self.on_demand
            || self.static_on_demand
            || self.hidden.contains(first)
            || self.imports.contains_key(first)
    }

    /// Keep a single static import `p.K.m` by its member name.
    pub(super) fn static_import(&mut self, written: &str, site: Evidence) {
        let (owner, member) = written.rsplit_once('.').unwrap_or(("", written));
        let imports = self.static_imports.entry(member.trim().to_owned());
        imports.or_default().push((owner.trim().to_owned(), site));
    }

    /// Keep a published type or member of this file.
    /// Keep the written supertype sites of the type at `at`: an inherited link cites them.
    pub(super) fn supertype_sites(
        &mut self,
        at: usize,
        site: &Declaration,
        anchor: impl Fn(&Range<usize>) -> Result<Evidence, String>,
    ) -> Result<(), String> {
        if let (Declaration::Class { supertypes, .. }, Some(ty)) = (site, self.types.get_mut(&at)) {
            ty.supertype_sites = supertypes
                .iter()
                .flatten()
                .map(anchor)
                .collect::<Result<_, _>>()?;
        }
        Ok(())
    }

    pub(super) fn record(
        &mut self,
        text: &str,
        site: &Declaration,
        (at, owner, name): (usize, Option<usize>, &str),
        qualified: &str,
        evidence: &EvidenceId,
        id: FactId,
    ) {
        let (modifiers, parameters) = match site {
            Declaration::Method {
                parameters,
                modifiers,
                ..
            } => (*modifiers, parameters),
            Declaration::Constructor { parameters, .. } => (None, parameters),
            _ => {
                let Declaration::Class {
                    kind,
                    supertypes,
                    implicit_constructor,
                    accessors,
                    ..
                } = site
                else {
                    return;
                };
                let written = |range: &Range<usize>| text.get(range.clone()).map(str::to_owned);
                let supertypes = supertypes
                    .as_ref()
                    .and_then(|all| all.iter().map(written).collect());
                let accessors = accessors.iter().filter_map(written).collect();
                let name = name.to_owned();
                self.types.insert(
                    at,
                    Type {
                        id,
                        name,
                        outer: owner,
                        supertypes,
                        implicit_constructor: *implicit_constructor,
                        accessors,
                        interface: *kind == ClassKind::Protocol,
                        supertype_sites: Vec::new(),
                    },
                );
                return;
            }
        };
        self.members.push(Member {
            at,
            owner: owner.unwrap_or(at),
            name: name.to_owned(),
            parameters: *parameters,
            modifiers,
            constructor: matches!(site, Declaration::Constructor { .. }),
            id,
            qualified: qualified.to_owned(),
            evidence: evidence.clone(),
        });
    }

    /// The member type `name` of the type at `outer`, or a top-level type if `outer` is `None`.
    pub(super) fn type_in(&self, outer: Option<usize>, name: &str) -> Option<usize> {
        let mut found = self
            .types
            .iter()
            .filter(|(_, t)| t.outer == outer && t.name == name);
        found
            .next()
            .map(|(at, _)| *at)
            .filter(|_| found.next().is_none())
    }

    /// The methods `name` of the type at `owner`, or its constructors if `name` is `None`.
    pub(super) fn declared(&self, owner: usize, name: Option<&str>) -> Vec<&Member> {
        self.members
            .iter()
            .filter(|m| {
                m.owner == owner
                    && m.constructor == name.is_none()
                    && name.is_none_or(|n| m.name == n)
            })
            .collect()
    }
}
