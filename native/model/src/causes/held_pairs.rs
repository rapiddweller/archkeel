// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The exact records of a held pair and its short display.

use std::collections::HashSet;
use std::fmt;

use super::HELD_SHOWN;
use crate::coverage::PairOrigin;

/// A pair and the identity and origin of its gap record, when known.
pub(crate) type Record<'a> = (&'a str, &'a str, Option<&'a str>, Option<PairOrigin>);

/// The module pairs that hold a scope. Several records can name the same pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    shown: Vec<String>,
    distinct: usize,
    pairs: Vec<(String, String)>,
    ids: Vec<Option<String>>,
    origins: Vec<PairOrigin>,
}

impl Held {
    /// The gap records `(source, target)` of a reason without a bound gap ID.
    #[cfg(test)]
    pub(crate) fn of<'a>(gaps: impl Iterator<Item = (&'a str, &'a str)>) -> Option<Self> {
        Self::collect(gaps.map(|(source, target)| (source, target, None, None)))
    }

    pub(crate) fn with_ids<'a>(
        gaps: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
    ) -> Option<Self> {
        Self::collect(gaps.map(|(source, target, id)| (source, target, Some(id), None)))
    }

    pub(crate) fn collect<'a>(gaps: impl Iterator<Item = Record<'a>>) -> Option<Self> {
        let mut shown = Vec::new();
        let mut pairs = Vec::new();
        let mut ids = Vec::new();
        let mut origins = Vec::new();
        let mut seen = HashSet::new();
        for (source, target, id, origin) in gaps {
            pairs.push((source.to_owned(), target.to_owned()));
            ids.push(id.map(str::to_owned));
            origins.extend(origin);
            if seen.insert((source, target)) && shown.len() < HELD_SHOWN {
                shown.push(format!("{source} -> {target}"));
            }
        }
        (!pairs.is_empty()).then_some(Self {
            shown,
            distinct: seen.len(),
            pairs,
            ids,
            origins,
        })
    }

    /// The origin of each record, in pair order, or empty when the rule does not state it.
    pub fn origins(&self) -> &[PairOrigin] {
        &self.origins
    }

    /// The number of distinct module pairs.
    pub fn count(&self) -> usize {
        self.distinct
    }

    /// Each gap record `(source, target)` that holds the rule (AD-484).
    pub fn pairs(&self) -> &[(String, String)] {
        &self.pairs
    }

    /// Each gap ID, in pair order. A named position can lack an ID.
    pub fn ids(&self) -> &[Option<String>] {
        &self.ids
    }

    /// The first pairs in the display.
    pub fn shown(&self) -> &[String] {
        &self.shown
    }

    pub(super) fn write(&self, formatter: &mut fmt::Formatter<'_>, what: &str) -> fmt::Result {
        let shown = self.shown.len();
        let hidden = self.distinct - shown;
        let unit = if self.distinct == 1 { "pair" } else { "pairs" };
        let records = self.pairs.len();
        write!(formatter, "{} module {unit} {what}", self.distinct)?;
        if records != self.distinct {
            write!(formatter, " (from {records} gap records)")?;
        }
        if hidden > 0 {
            write!(formatter, " (showing {shown})")?;
        }
        write!(formatter, ": {}", self.shown.join(", "))?;
        match hidden {
            0 => Ok(()),
            more => write!(formatter, " and {more} more pairs"),
        }
    }
}
