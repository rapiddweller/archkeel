// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind a proven Debug root to all its compiler units and configurations (AD-1970).

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Eq, Ord, PartialEq, PartialOrd)]
enum Reason {
    Erased,
    Unresolved,
    Unreviewed,
    Limit,
    OutsideFormatting,
}

impl Reason {
    fn read(value: &str) -> Option<Self> {
        match value {
            "erased" => Some(Self::Erased),
            "unresolved" => Some(Self::Unresolved),
            "unreviewed" => Some(Self::Unreviewed),
            "limit" => Some(Self::Limit),
            "outside_formatting" => Some(Self::OutsideFormatting),
            _ => None,
        }
    }

    fn description(&self) -> &'static str {
        match self {
            Self::Erased => "erased type",
            Self::Unresolved => "unresolved type",
            Self::Unreviewed => "unproved formatter",
            Self::Limit => "recursive or deep formatter tree",
            Self::OutsideFormatting => "trait object outside a proved formatting site",
        }
    }
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Stop {
    path: String,
    line: i64,
    col: i64,
    reason: Reason,
    ty: Option<String>,
}

impl fmt::Display for Stop {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "Debug route stops at {}", self.reason.description())?;
        if let Some(ty) = &self.ty {
            write!(out, " `{ty}`")?;
        }
        write!(
            out,
            " at {}:{}:{}",
            self.path,
            self.line,
            self.col.saturating_add(1)
        )
    }
}

#[derive(Default)]
struct Module {
    roots: BTreeMap<String, BTreeSet<String>>,
    unbound_roots: BTreeSet<String>,
    debug_trait: Option<String>,
    origins: BTreeMap<String, BTreeSet<String>>,
    fields: BTreeSet<(String, String, String)>,
    receivers: BTreeSet<String>,
    stop: Option<Stop>,
}

impl Module {
    fn closed(&self) -> bool {
        let Some(debug) = &self.debug_trait else {
            return false;
        };
        !self.unbound_roots.contains(debug)
            && self.stop.is_none()
            && !self.roots.is_empty()
            && self.roots.iter().all(|(unit, traits)| {
                traits.contains(debug) && self.fields_cover_origins(unit, debug)
            })
    }

    fn fields_cover_origins(&self, unit: &str, debug: &str) -> bool {
        let Some(origins) = self.origins.get(unit) else {
            return false;
        };
        !origins.is_empty()
            && origins.iter().all(|owner| {
                self.fields
                    .contains(&(unit.to_owned(), owner.clone(), debug.to_owned()))
            })
    }
}

#[derive(Default)]
pub(crate) struct Formatting(BTreeMap<String, Module>);

impl Formatting {
    pub(crate) fn root<'a>(
        &mut self,
        module: &str,
        unit: Option<String>,
        traits: impl Iterator<Item = &'a String>,
    ) {
        let module = self.0.entry(module.to_owned()).or_default();
        let roots = if let Some(unit) = unit {
            module.roots.entry(unit).or_default()
        } else {
            &mut module.unbound_roots
        };
        roots.extend(traits.cloned());
    }

    pub(crate) fn record(
        &mut self,
        kind: &str,
        row: &Value,
        text: impl Fn(&str) -> Option<String>,
        receivers: BTreeSet<String>,
    ) -> Option<()> {
        let module = self.0.entry(text("m")?).or_default();
        let unit = text("unit")?;
        let owner = text("owner")?;
        let path = text("file")?;
        let line = row.get("line")?.as_i64()?;
        let col = row.get("col")?.as_i64()?;
        if !row.get("stop")?.is_null() {
            let reason = Reason::read(&text("stop")?)?;
            let stop = Stop {
                path,
                line,
                col,
                reason,
                ty: text("hop"),
            };
            if module.stop.as_ref().is_none_or(|seen| &stop < seen) {
                module.stop = Some(stop);
            }
            return Some(());
        }
        let _ty = text("ty")?;
        let trait_name = text("tr")?;
        if receivers.len() != row.get("receivers")?.as_array()?.len() {
            return None;
        }
        match kind {
            "fmt_origin" => {
                if module
                    .debug_trait
                    .as_ref()
                    .is_some_and(|name| name != &trait_name)
                {
                    return None;
                }
                module.debug_trait = Some(trait_name);
                module.origins.entry(unit).or_default().insert(owner);
            }
            "fmt_field" => {
                let _slot = text("slot")?;
                module.fields.insert((unit, owner, trait_name));
            }
            "fmt_arg" => {
                let _slot = text("slot")?;
                return Some(());
            }
            _ => return None,
        }
        module.receivers.extend(receivers);
        Some(())
    }

    pub(crate) fn receivers(&self, module: &str) -> impl Iterator<Item = &String> {
        self.0.get(module).into_iter().flat_map(|m| &m.receivers)
    }

    pub(crate) fn debug_trait(&self, module: &str) -> Option<&str> {
        self.0.get(module)?.debug_trait.as_deref()
    }

    pub(crate) fn first_stop(&self, modules: &[String]) -> Option<&Stop> {
        modules
            .iter()
            .filter_map(|module| self.0.get(module))
            .filter(|module| !module.roots.is_empty())
            .filter_map(|module| module.stop.as_ref())
            .min()
    }

    pub(crate) fn closed(&self) -> BTreeSet<String> {
        self.0
            .iter()
            .filter(|(_, proof)| proof.closed())
            .map(|(module, _)| module.clone())
            .collect()
    }
}
