// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decode compiler rows and keep each runtime choice with its written binding.

use archkeel_facts::data::{GapData, GapEffect, OperationAnchor, RuntimeSite, RuntimeSiteKind};
use archkeel_facts::door::{UnresolvedCause, Use};
use archkeel_facts::{GapFact, Record};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn indexed_name(value: &Value, names: &[String]) -> Option<String> {
    names.get(usize::try_from(value.as_u64()?).ok()?).cloned()
}

pub(super) fn read_bindings(value: &Value, names: &[String]) -> Option<Vec<super::ModuleEntry>> {
    value
        .as_array()?
        .iter()
        .map(|entry| {
            let [name, identity, exposed, original, reexport, publication] =
                entry.as_array()?.as_slice()
            else {
                return None;
            };
            let reexport = reexport.as_bool()?;
            if !reexport && !publication.is_null() {
                return None;
            }
            Some(super::ModuleEntry {
                name: indexed_name(name, names)?,
                identity: indexed_name(identity, names)?,
                exposed: exposed.as_bool()?,
                original: indexed_name(original, names)?,
                reexport,
                publication: serde_json::from_value(publication.clone()).ok()?,
            })
        })
        .collect()
}

fn read_unresolved(cause: Option<&Value>, names: &[String]) -> Option<Use> {
    let cause = match cause {
        Some(Value::String(cause)) => UnresolvedCause::parse(cause)?,
        Some(cause) => UnresolvedCause::parse(&indexed_name(cause, names)?)?,
        None => UnresolvedCause::Unavailable,
    };
    Some(Use::Unresolved(cause))
}

fn read_optional(value: &Value, names: &[String]) -> Option<Option<String>> {
    if value.is_null() {
        Some(None)
    } else {
        Some(Some(indexed_name(value, names)?))
    }
}

fn read_optional_pair(value: &Value, names: &[String]) -> Option<Option<(String, String)>> {
    if value.is_null() {
        return Some(None);
    }
    let [left, right] = value.as_array()?.as_slice() else {
        return None;
    };
    Some(Some((
        indexed_name(left, names)?,
        indexed_name(right, names)?,
    )))
}

pub(super) fn read_use(value: &Value, cause: Option<&Value>, names: &[String]) -> Option<Use> {
    if value.is_null() {
        return read_unresolved(cause, names);
    }
    match value.as_array()?.as_slice() {
        [tag, _, module, name, identity, prefix, origin @ ..] if tag.as_u64() == Some(0) => {
            Some(Use::Entry {
                module: indexed_name(module, names)?,
                name: read_optional(name, names)?,
                identity: indexed_name(identity, names)?,
                prefix: prefix.as_bool()?,
                origin: match origin {
                    [] => None,
                    [value] => read_optional_pair(value, names)?,
                    _ => return None,
                },
            })
        }
        [tag, fields @ ..] if tag.as_u64() == Some(1) => read_operation(fields, names),
        [tag, name] if tag.as_u64() == Some(2) => Some(Use::Publication {
            name: indexed_name(name, names)?,
        }),
        [tag, krate, identity, path @ ..] if tag.as_u64() == Some(3) => Some(Use::External {
            krate: indexed_name(krate, names)?,
            identity: indexed_name(identity, names)?,
            macro_path: match path {
                [] => None,
                [path] => Some(indexed_name(path, names)?),
                _ => return None,
            },
        }),
        _ => None,
    }
}

fn read_operation(fields: &[Value], names: &[String]) -> Option<Use> {
    let [_, module, name, owner, callable, external, nominal, facade, implementation, member, field, visibility @ ..] =
        fields
    else {
        return None;
    };
    let field = field.as_bool()?;
    let field_public = match visibility {
        [] => None,
        [public] if field => Some(public.as_bool()?),
        _ => return None,
    };
    let owner = read_optional(owner, names)?;
    let callable = indexed_name(callable, names)?;
    let member = read_optional(member, names)?;
    let nominal = nominal.as_bool()?;
    if field
        && (!nominal
            || external.as_bool()?
            || !implementation.is_null()
            || !facade.is_null()
            || callable.is_empty()
            || member.as_ref().is_none_or(String::is_empty)
            || owner
                .as_ref()
                .is_none_or(|id| id.is_empty() || id == &callable))
    {
        return None;
    }
    let (module, facade) = if external.as_bool()? {
        (None, None)
    } else {
        let facade = match facade.as_array() {
            Some(values) => {
                let [route] = values.as_slice() else {
                    return None;
                };
                Some(indexed_name(route, names)?)
            }
            None if facade.is_null() => None,
            None => return None,
        };
        (Some(indexed_name(module, names)?), facade)
    };
    Some(Use::Operation {
        module,
        facade,
        name: indexed_name(name, names)?,
        owner,
        callable,
        member,
        field,
        field_public,
        nominal,
        implementation: read_optional_pair(implementation, names)?.map(|(_, key)| key),
    })
}

pub(super) fn read_callback(
    used: Use,
    row: &Value,
    names: &[String],
    file: &str,
) -> (Use, Option<RuntimeSite>) {
    if used != Use::Unresolved(UnresolvedCause::GenericOrVirtual) {
        return (used, None);
    }
    let used = match (row.get("bound_callback"), row.get("bound_field")) {
        (Some(Value::Bool(true)), None) => Use::Unresolved(UnresolvedCause::BoundCallback),
        (None, Some(Value::Bool(true))) => used,
        _ => return (used, None),
    };
    let site = (|| {
        let [item, expression, signature] = row.get("callback")?.as_array()?.as_slice() else {
            return None;
        };
        let item = indexed_name(item, names).filter(|name| !name.is_empty())?;
        let expression = indexed_name(expression, names)?;
        let signature = indexed_name(signature, names).filter(|ty| !ty.is_empty())?;
        let anchor = OperationAnchor::of(&item, &expression)?;
        let witness = serde_json::to_string(&(&item, expression, signature)).ok()?;
        RuntimeSite::exact(file, &item, anchor, &witness)
    })();
    (used, site)
}

pub(super) fn observe(
    used: Use,
    site: Option<&RuntimeSite>,
    module: &str,
    evidence: &str,
    gaps: &mut BTreeMap<String, Record<GapFact>>,
) -> Use {
    let Some(site) = site else { return used };
    let reason = "The caller supplies the target of a Rust generic callback";
    let mut data = GapData::at(reason, module);
    data.effect = Some(GapEffect::Edges {
        sources: vec![archkeel_facts::ids::ModuleName::new(module)],
    });
    data.runtime_hazard = true;
    data.runtime_site_kind = Some(RuntimeSiteKind::RustDispatch);
    data.runtime_site = Some(site.clone());
    let (id, gap) =
        Record::unknown_gap(reason, Some(evidence), module, GapFact::CollectionGap(data));
    let observed = gaps.entry(id).or_insert(gap);
    if observed.payload().data().runtime_site.as_ref() != Some(site) {
        return used;
    }
    match used {
        Use::Unresolved(UnresolvedCause::BoundCallback) => {
            Use::Unresolved(UnresolvedCause::WindowedCallback)
        }
        Use::Unresolved(UnresolvedCause::GenericOrVirtual) => {
            Use::Unresolved(UnresolvedCause::WindowedField)
        }
        _ => used,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_bound_complete_operation_creates_a_callback_window() {
        let names = ["app::apply", "f()", "F"].map(String::from);
        let mut gaps = BTreeMap::new();
        let mut check = |row: Value| {
            let (used, site) = read_callback(
                Use::Unresolved(UnresolvedCause::GenericOrVirtual),
                &row,
                &names,
                "src/lib.rs",
            );
            observe(used, site.as_ref(), "app", "EVD-call", &mut gaps)
        };
        assert_eq!(
            check(json!({"callback":[0,1,2]})),
            Use::Unresolved(UnresolvedCause::GenericOrVirtual)
        );
        for row in [
            json!({"bound_callback":true}),
            json!({"bound_callback":true,"callback":[0,1,3]}),
        ] {
            assert_eq!(check(row), Use::Unresolved(UnresolvedCause::BoundCallback));
        }
        let live = check(json!({"bound_callback":true, "callback":[0,1,2]}));
        assert_eq!(live, Use::Unresolved(UnresolvedCause::WindowedCallback));
        assert_eq!(
            serde_json::to_value(live).unwrap(),
            json!({"Unresolved":"generic_or_virtual"})
        );
        assert_eq!(gaps.len(), 1);
        let gap = gaps.values().next().unwrap();
        assert_eq!(gap.evidence_ids[0].as_str(), "EVD-call");
        assert_eq!(
            gap.payload().data().runtime_site_kind,
            Some(RuntimeSiteKind::RustDispatch)
        );
        assert!(gap.payload().data().runtime_hazard);
    }
}
