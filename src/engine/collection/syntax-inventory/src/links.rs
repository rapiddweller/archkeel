// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Link a written call to one declaration by its written form (JLS 6.5.5, 15.9, 15.12.1).
//! No type inference: a call that the written names do not decide stays open with its reason.
use super::declaration::{CallForm, Declaration, Parameters};
use super::imports::{import_id, Names};
use archkeel_facts::envelope::Evidence;
use archkeel_facts::identity::package_of;
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::NavigationBinding;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// `Object` declares these methods, so an overload of one can exist that no scanned file shows.
const OBJECT_METHODS: [&str; 9] = [
    "clone",
    "equals",
    "finalize",
    "getClass",
    "hashCode",
    "notify",
    "notifyAll",
    "toString",
    "wait",
];
const UNREAD: &str = "no call resolver ran";
const UNREAD_FORM: &str =
    "the receiver is an expression, a variable or super; its type is not read";
const UNREAD_CALL: &str = "this form of call is not read";
const NO_MEMBER: &str = "the call is outside a published method";
const OWN: &str = "own type; navigation only";
const IMPORTED: &str = "single-type import; navigation only";
const PACKAGE: &str = "type of the same file or package; navigation only";
const WRITTEN: &str = "written type of the receiver variable; navigation only";
const OPEN: &str = "no single declaration fits";
const NO_IMPORT: &str = "the written names decide no receiver type";
const UNDECIDED: &str = "a supertype that the written names do not decide can declare it";
const ACCESSOR: &str = "a record component declares the name";
const INCOMPLETE: &str = "a file of the call or of its types has incomplete names";
const STATIC: &str = "a static import on demand can hide the type";
const OBJECT: &str = "Object declares the name";
const INHERITED: &str = "only a supertype declares it";
const UNWRITTEN: &str = "a constructor is not written";
const NO_FIT: &str = "no declaration takes the arguments";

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
}

pub(super) struct Member {
    /// The offsets of its written name and of the name of its type.
    pub(super) at: usize,
    pub(super) owner: usize,
    pub(super) name: String,
    pub(super) parameters: Option<Parameters>,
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

    /// Keep a published type or member of this file.
    pub(super) fn record(
        &mut self,
        text: &str,
        site: &Declaration,
        (at, owner, name): (usize, Option<usize>, &str),
        qualified: &str,
        evidence: &EvidenceId,
        id: FactId,
    ) {
        let (Declaration::Method { parameters, .. } | Declaration::Constructor { parameters, .. }) =
            site
        else {
            if let Declaration::Class {
                supertypes,
                implicit_constructor,
                accessors,
                ..
            } = site
            {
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
                    },
                );
            }
            return;
        };
        self.members.push(Member {
            at,
            owner: owner.unwrap_or(at),
            name: name.to_owned(),
            parameters: *parameters,
            constructor: matches!(site, Declaration::Constructor { .. }),
            id,
            qualified: qualified.to_owned(),
            evidence: evidence.clone(),
        });
    }

    /// The member type `name` of the type at `outer`, or a top-level type if `outer` is `None`.
    fn type_in(&self, outer: Option<usize>, name: &str) -> Option<usize> {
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
    fn declared(&self, owner: usize, name: Option<&str>) -> Vec<&Member> {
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

/// A type: its file in the part and the offset of its name.
type At = (usize, usize);

/// A call decided by its written form.
pub(super) struct Link<'a> {
    pub(super) member: &'a Member,
    pub(super) target_module: &'a str,
    pub(super) binding: NavigationBinding,
    pub(super) reason: &'static str,
}

/// The declarations of one part, with the supertypes that the written names decide.
pub(super) struct Index<'a> {
    files: &'a [File],
    by_path: BTreeMap<&'a str, usize>,
    names: &'a Names,
    selected: &'a [String],
    /// The project supertypes of a type, all of them, or `None` if a supertype is not certain.
    ancestors: BTreeMap<At, Option<Vec<At>>>,
}

impl<'a> Index<'a> {
    pub(super) fn new(files: &'a [File], names: &'a Names, selected: &'a [String]) -> Self {
        let by_path = files
            .iter()
            .enumerate()
            .map(|(i, f)| (f.path.as_str(), i))
            .collect();
        Self {
            files,
            by_path,
            names,
            selected,
            ancestors: BTreeMap::new(),
        }
    }

    fn ancestors(&mut self, at: At, visiting: &mut BTreeSet<At>) -> Option<Vec<At>> {
        if let Some(known) = self.ancestors.get(&at) {
            return known.clone();
        }
        // A cycle does not compile. Keep the type open.
        if !visiting.insert(at) {
            return None;
        }
        let files = self.files;
        let ty = &files[at.0].types[&at.1];
        let found = ty.supertypes.as_ref().and_then(|written| {
            let mut all = Vec::new();
            for name in written {
                let (supertype, _) = self.type_named(at.0, ty.outer, name, visiting)?;
                all.push(supertype);
                all.extend(self.ancestors(supertype, visiting)?);
            }
            Some(all)
        });
        visiting.remove(&at);
        self.ancestors.insert(at, found.clone());
        found
    }

    /// The type that a simple name names from inside the type at `from` (JLS 6.5.5.1), and the
    /// import that names it. `None` if the written names do not decide it.
    fn type_named(
        &mut self,
        file: usize,
        from: Option<usize>,
        name: &str,
        visiting: &mut BTreeSet<At>,
    ) -> Option<(At, Option<FactId>)> {
        let files = self.files;
        let f = &files[file];
        if name.contains('.') || f.hidden.contains(name) {
            return None;
        }
        let mut at = from;
        while let Some(offset) = at {
            if let Some(member) = f.type_in(Some(offset), name) {
                return Some(((file, member), None));
            }
            // An inherited member type or field of this name hides the type that we look for.
            let ancestors = self.ancestors((file, offset), visiting)?;
            if ancestors.iter().any(|&(s, t)| {
                files[s].type_in(Some(t), name).is_some() || files[s].hidden.contains(name)
            }) {
                return None;
            }
            at = f.types[&offset].outer;
        }
        if let Some(top) = f.type_in(None, name) {
            return Some(((file, top), None));
        }
        let package = package_of(&f.module);
        let (import, module) = match f.imports.get(name) {
            Some(Some((module, site))) => {
                (Some(import_id(&f.module, module, site)), module.clone())
            }
            Some(None) => return None,
            None if package.is_empty() => (None, name.to_owned()),
            None => (None, format!("{package}.{name}")),
        };
        let target = *self
            .by_path
            .get(self.names.target(&module, self.selected).ok()?.as_str())?;
        Some(((target, files[target].type_in(None, name)?), import))
    }

    /// The type that a written path `A.B` names from inside the type at `from`: `A` as a simple
    /// name, then each member type that the type before it declares.
    fn type_path(
        &mut self,
        file: usize,
        from: usize,
        path: &str,
        visiting: &mut BTreeSet<At>,
    ) -> Option<(At, Option<FactId>)> {
        let mut segments = path.split('.').map(str::trim);
        let (mut at, import) = self.type_named(file, Some(from), segments.next()?, visiting)?;
        for segment in segments {
            at = (at.0, self.files[at.0].type_in(Some(at.1), segment)?);
        }
        Some((at, import))
    }

    /// The declaration that a written call of `file` selects, or the reason why it selects none.
    pub(super) fn select(&mut self, file: usize, call: &Pending) -> Result<Link<'a>, String> {
        let files = self.files;
        let form = call.form.as_ref().ok_or(UNREAD)?;
        let caller = call.caller.ok_or(NO_MEMBER)?;
        let f = &files[file];
        if f.incomplete {
            return Err(INCOMPLETE.to_owned());
        }
        let mut at = f
            .members
            .iter()
            .find(|m| m.at == caller)
            .ok_or(NO_MEMBER)?
            .owner;
        let written = call.name.rsplit('.').next().unwrap_or(&call.name).trim();
        let mut visiting = BTreeSet::new();
        let own = |member: &'a Member, at: usize| Link {
            member,
            target_module: &f.module,
            binding: NavigationBinding::Receiver {
                class_id: f.types[&at].id.clone(),
            },
            reason: OWN,
        };
        match form {
            CallForm::Other => Err(UNREAD_FORM.to_owned()),
            CallForm::Unread => Err(UNREAD_CALL.to_owned()),
            CallForm::ThisConstructor(n) => Ok(own(constructor(f, at, *n)?, at)),
            CallForm::This(n) => self
                .method((file, at), written, *n, &mut visiting)?
                .map(|member| own(member, at))
                .ok_or_else(|| OPEN.to_owned()),
            CallForm::Bare(n) => loop {
                if let Some(member) = self.method((file, at), written, *n, &mut visiting)? {
                    break Ok(own(member, at));
                }
                at = f.types[&at].outer.ok_or(OPEN)?;
            },
            CallForm::Variable(_, n) => {
                let written_type = call.receiver.as_deref().ok_or(NO_IMPORT)?;
                let evidence = call.written.as_ref().ok_or(NO_IMPORT)?.id.clone();
                let ((target, ty), _) = self
                    .type_path(file, at, written_type, &mut visiting)
                    .ok_or(NO_IMPORT)?;
                let member = self
                    .method((target, ty), written, *n, &mut visiting)?
                    .ok_or_else(|| OPEN.to_owned())?;
                Ok(Link {
                    member,
                    target_module: &files[target].module,
                    binding: NavigationBinding::WrittenName { evidence },
                    reason: WRITTEN,
                })
            }
            CallForm::Type(_, n) | CallForm::New(n) => {
                let named = call.receiver.as_deref().unwrap_or(&call.name);
                let ((target, ty), import) = self
                    .type_named(file, Some(at), named, &mut visiting)
                    .ok_or(NO_IMPORT)?;
                // Only an expression `T` can name a field; `new T()` names a type.
                if f.static_on_demand && matches!(form, CallForm::Type(..)) {
                    return Err(STATIC.to_owned());
                }
                let member = if matches!(form, CallForm::New(_)) {
                    constructor(&files[target], ty, *n)?
                } else {
                    self.method((target, ty), written, *n, &mut visiting)?
                        .ok_or_else(|| OPEN.to_owned())?
                };
                let written = call.written.as_ref().unwrap_or(&call.evidence);
                let (binding, reason) = match import {
                    Some(import_id) => (NavigationBinding::Import { import_id }, IMPORTED),
                    None => (
                        NavigationBinding::WrittenName {
                            evidence: written.id.clone(),
                        },
                        PACKAGE,
                    ),
                };
                Ok(Link {
                    member,
                    target_module: &files[target].module,
                    binding,
                    reason,
                })
            }
        }
    }

    /// A method `name` that the type at `at` declares, `None` if it has no member of this name,
    /// or the reason why the written arguments do not decide it.
    fn method(
        &mut self,
        (file, at): At,
        name: &str,
        arguments: usize,
        visiting: &mut BTreeSet<At>,
    ) -> Result<Option<&'a Member>, String> {
        let files = self.files;
        if files[file].types[&at].accessors.contains(name) {
            return Err(ACCESSOR.to_owned());
        }
        let Some(ancestors) = self.ancestors((file, at), visiting) else {
            return Err(UNDECIDED.to_owned());
        };
        if files[file].incomplete || ancestors.iter().any(|&(f, _)| files[f].incomplete) {
            return Err(INCOMPLETE.to_owned());
        }
        let inherited: Vec<_> = ancestors
            .iter()
            .flat_map(|&(f, t)| files[f].declared(t, Some(name)))
            .collect();
        let own = files[file].declared(at, Some(name));
        if own.is_empty() && inherited.is_empty() {
            return Ok(None);
        }
        if OBJECT_METHODS.contains(&name) {
            return Err(OBJECT.to_owned());
        }
        let member = pick(own.into_iter().chain(inherited.iter().copied()), arguments)?;
        if inherited.iter().any(|m| std::ptr::eq(*m, member)) {
            return Err(INHERITED.to_owned());
        }
        Ok(Some(member))
    }
}

/// The one constructor of the type at `at` that takes the written arguments.
fn constructor(file: &File, at: usize, arguments: usize) -> Result<&Member, String> {
    if file.incomplete {
        return Err(INCOMPLETE.to_owned());
    }
    if file.types[&at].implicit_constructor {
        return Err(UNWRITTEN.to_owned());
    }
    pick(file.declared(at, None), arguments)
}

/// The one declaration that takes the written arguments.
fn pick<'a>(
    declared: impl IntoIterator<Item = &'a Member>,
    arguments: usize,
) -> Result<&'a Member, String> {
    let mut fitting = Vec::new();
    for member in declared {
        if member.parameters.ok_or(OPEN)?.accept(arguments) {
            fitting.push(member);
        }
    }
    match fitting.as_slice() {
        [member] => Ok(member),
        [] => Err(NO_FIT.to_owned()),
        several => Err(format!("{} declarations fit", several.len())),
    }
}
