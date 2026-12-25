// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Link a written call to one declaration by its written form (JLS 6.5.5, 15.9, 15.12.1).
//! No type inference: a call that the written names do not decide stays open with its reason.
use super::declaration::{Access, CallForm};
use super::imports::{import_id, Names};
use super::written::Member;
pub(super) use super::written::{File, Pending};
use archkeel_facts::envelope::Evidence;
use archkeel_facts::identity::package_of;
use archkeel_facts::ids::FactId;
use archkeel_facts::nested::NavigationBinding;
use std::collections::{BTreeMap, BTreeSet};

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
const INHERITED: &str = "inherited from a written supertype; navigation only";
const UNDECIDED_ACCESS: &str =
    "the modifiers of a supertype method do not decide if it is inherited";
const STATIC_IMPORT: &str = "single static import; navigation only";
const UNWRITTEN: &str = "a constructor is not written";
const NO_FIT: &str = "no declaration takes the arguments";

/// A type: its file in the part and the offset of its name.
type At = (usize, usize);

/// A call decided by its written form.
pub(super) struct Link<'a> {
    pub(super) member: &'a Member,
    pub(super) target_module: &'a str,
    pub(super) binding: NavigationBinding,
    pub(super) reason: &'static str,
    /// The written place that a `WrittenName` binding names.
    pub(super) written: Option<Evidence>,
}

/// The declarations of one part, with the supertypes that the written names decide.
pub(super) struct Index<'a> {
    files: &'a [File],
    by_path: BTreeMap<&'a str, usize>,
    names: &'a Names,
    selected: &'a [String],
    /// The project supertypes of a type, all of them, or `None` if a supertype is not certain.
    ancestors: BTreeMap<At, Option<Vec<At>>>,
    /// The scan root of each file, by its index.
    roots: Vec<Option<&'a str>>,
}

impl<'a> Index<'a> {
    pub(super) fn new(
        files: &'a [File],
        names: &'a Names,
        (selected, roots): (&'a [String], &'a [String]),
    ) -> Self {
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
            roots: files.iter().map(|f| root_of(&f.path, roots)).collect(),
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
        // Another source set or module can be compiled apart (a test set, a second module): a
        // type of the package that it holds decides nothing without an import.
        if import.is_none() && self.roots[target] != self.roots[file] {
            return None;
        }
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
        match form {
            CallForm::Other => Err(UNREAD_FORM.to_owned()),
            CallForm::Unread => Err(UNREAD_CALL.to_owned()),
            CallForm::ThisConstructor(n) => self.own((file, at), constructor(f, at, *n)?, None),
            CallForm::This(n) => {
                let (member, via) = self
                    .method((file, at), written, *n, &mut visiting)?
                    .ok_or(OPEN)?;
                self.own((file, at), member, via)
            }
            CallForm::Bare(n) => loop {
                if let Some((member, via)) = self.method((file, at), written, *n, &mut visiting)? {
                    break self.own((file, at), member, via);
                }
                match f.types[&at].outer {
                    Some(outer) => at = outer,
                    None => break self.imported(file, written, *n, &mut visiting),
                }
            },
            CallForm::Variable(_, n) => {
                let written_type = call.receiver.as_deref().ok_or(NO_IMPORT)?;
                let evidence = call.written.as_ref().ok_or(NO_IMPORT)?.id.clone();
                let ((target, ty), _) = self
                    .type_path(file, at, written_type, &mut visiting)
                    .ok_or(NO_IMPORT)?;
                let (member, via) = self
                    .method((target, ty), written, *n, &mut visiting)?
                    .ok_or(OPEN)?;
                Ok(Link {
                    member,
                    target_module: &files[via.map_or(target, |(owner, _)| owner)].module,
                    binding: NavigationBinding::WrittenName { evidence },
                    reason: WRITTEN,
                    written: call.written.clone(),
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
                let (member, via) = if matches!(form, CallForm::New(_)) {
                    (constructor(&files[target], ty, *n)?, None)
                } else {
                    self.method((target, ty), written, *n, &mut visiting)?
                        .ok_or(OPEN)?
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
                    target_module: &files[via.map_or(target, |(owner, _)| owner)].module,
                    binding,
                    reason,
                    written: Some(written.clone()),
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
    ) -> Result<Option<(&'a Member, Option<At>)>, String> {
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
        // A package-private method passes only through types of one package.
        let package = package_of(&files[file].module);
        let one_package = ancestors
            .iter()
            .all(|&(f, _)| package_of(&files[f].module) == package);
        let declared = ancestors.iter().flat_map(|&(f, t)| {
            let interface = files[f].types[&t].interface;
            let local = package_of(&files[f].module) == package;
            let found = files[f].declared(t, Some(name));
            found
                .into_iter()
                .map(move |m| (m, (f, t), interface, local))
        });
        let mut inherited = Vec::new();
        for (member, owner, interface, local) in declared {
            if inherits(member, interface, (local, one_package)).ok_or(UNDECIDED_ACCESS)? {
                inherited.push((member, owner));
            }
        }
        let own = files[file].declared(at, Some(name));
        if own.is_empty() && inherited.is_empty() {
            return Ok(None);
        }
        if OBJECT_METHODS.contains(&name) {
            return Err(OBJECT.to_owned());
        }
        let member = pick(
            own.into_iter().chain(inherited.iter().map(|(m, _)| *m)),
            arguments,
        )?;
        let via = inherited
            .iter()
            .find(|(m, _)| std::ptr::eq(*m, member))
            .map(|(_, owner)| *owner);
        Ok(Some((member, via)))
    }

    /// The link of a call that the type at `at` decides: its own member, or a member inherited
    /// from `via` through a written supertype.
    fn own(
        &mut self,
        (file, at): At,
        member: &'a Member,
        via: Option<At>,
    ) -> Result<Link<'a>, String> {
        let f = &self.files[file];
        let Some(via) = via else {
            return Ok(Link {
                member,
                target_module: &f.module,
                binding: NavigationBinding::Receiver {
                    class_id: f.types[&at].id.clone(),
                },
                reason: OWN,
                written: None,
            });
        };
        let site = self.supertype_site((file, at), via).ok_or(UNDECIDED)?;
        Ok(Link {
            member,
            target_module: &self.files[via.0].module,
            binding: NavigationBinding::WrittenName {
                evidence: site.id.clone(),
            },
            reason: INHERITED,
            written: Some(site.clone()),
        })
    }

    /// The written supertype of the type at `at` through which it inherits from `target`.
    fn supertype_site(&mut self, at: At, target: At) -> Option<&'a Evidence> {
        let files = self.files;
        let ty = &files[at.0].types[&at.1];
        for (name, site) in ty.supertypes.as_ref()?.iter().zip(&ty.supertype_sites) {
            let (direct, _) = self.type_named(at.0, ty.outer, name, &mut BTreeSet::new())?;
            if direct == target
                || self
                    .ancestors(direct, &mut BTreeSet::new())?
                    .contains(&target)
            {
                return Some(site);
            }
        }
        None
    }

    /// A static method that one single static import of the file names, when no type around the
    /// call has a method of this name (JLS 15.12.1).
    fn imported(
        &mut self,
        file: usize,
        name: &str,
        arguments: usize,
        visiting: &mut BTreeSet<At>,
    ) -> Result<Link<'a>, String> {
        let f = &self.files[file];
        let Some([(written, site)]) = f.static_imports.get(name).map(Vec::as_slice) else {
            return Err(if f.static_on_demand { STATIC } else { OPEN }.to_owned());
        };
        let simple = written.rsplit('.').next().unwrap_or(written);
        let target = self
            .names
            .target(written, self.selected)
            .ok()
            .and_then(|path| self.by_path.get(path.as_str()).copied())
            .ok_or(NO_IMPORT)?;
        let ty = self.files[target].type_in(None, simple).ok_or(NO_IMPORT)?;
        let (member, via) = self
            .method((target, ty), name, arguments, visiting)?
            .ok_or(OPEN)?;
        // A single static import brings only static members.
        if !member.modifiers.is_some_and(|m| m.is_static) {
            return Err(OPEN.to_owned());
        }
        Ok(Link {
            member,
            target_module: &self.files[via.map_or(target, |(owner, _)| owner)].module,
            binding: NavigationBinding::WrittenName {
                evidence: site.id.clone(),
            },
            reason: STATIC_IMPORT,
            written: Some(site.clone()),
        })
    }
}

/// The longest scan root that holds `path`.
fn root_of<'r>(path: &str, roots: &'r [String]) -> Option<&'r str> {
    roots
        .iter()
        .filter(|root| *root == "." || path.starts_with(&format!("{root}/")))
        .max_by_key(|root| root.len())
        .map(String::as_str)
}

/// Whether a subtype inherits `member`, `None` if its written modifiers do not say (JLS 8.4.8).
/// A package-private method of the caller's package behind a type of another package is `None`:
/// a missing proof is never "not inherited".
fn inherits(member: &Member, interface: bool, (local, one_package): (bool, bool)) -> Option<bool> {
    let modifiers = member.modifiers?;
    Some(match modifiers.access {
        Access::Private => false,
        _ if interface && modifiers.is_static => false,
        Access::Package if !interface && !local => false,
        Access::Package if !interface && !one_package => return None,
        _ => true,
    })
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
