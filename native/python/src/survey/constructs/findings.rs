// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the construct survey finds in the modules.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::sections::SignalFact;
use archkeel_facts::{ConstructFact, Record};

use crate::survey::support::{Construct, Support};

pub(in crate::survey) struct Findings {
    pub(in crate::survey) records: Vec<Record<ConstructFact>>,
    pub(in crate::survey) signals: Vec<Record<SignalFact>>,
    pub(in crate::survey) support: Support,
    pub(in crate::survey) protocol_unchanged: bool,
    /// The same, with each trojan horse site taken as bounded by a declaration (AD-1640).
    pub(in crate::survey) protocol_if_declared: bool,
    /// The names that the module binds to a construct callable, for its importers: `c` in
    /// `from typing import cast as c`, `get` in `get = getattr`.
    pub(in crate::survey) exports: BTreeMap<String, BTreeSet<Construct>>,
}
