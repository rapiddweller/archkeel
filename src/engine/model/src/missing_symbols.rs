// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Why a run has no usable symbol table (AD-4555). A reader gets the table or this reason.

use std::fmt;

use archkeel_facts::language::Language;

use crate::symbols::Symbols;

/// The reason that a symbol table or its member reads are missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingSymbols<'a> {
    /// The collector states no symbol facts.
    NotCollected(Language),
    /// The collector states symbols, but not who reads their members.
    NoMemberReads(Language),
    /// No declaration of the contract asked for the table.
    NotRequested,
    /// Model found a contradiction in the symbol facts.
    Refused(&'a str),
}

impl fmt::Display for MissingSymbols<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotCollected(language) => {
                write!(
                    out,
                    "the {} collector states no symbol facts",
                    language.as_str()
                )
            }
            Self::NoMemberReads(language) => {
                write!(
                    out,
                    "the {} collector records no member read",
                    language.as_str()
                )
            }
            Self::NotRequested => out.write_str("the run did not request the symbol table"),
            Self::Refused(why) => write!(out, "the symbol facts are not consistent: {why}"),
        }
    }
}

/// The derived table, when the run requested it and Model did not refuse it.
pub(crate) fn usable(table: Option<&Symbols>) -> Result<&Symbols, MissingSymbols<'_>> {
    let table = table.ok_or(MissingSymbols::NotRequested)?;
    match &table.broken {
        Some(why) => Err(MissingSymbols::Refused(why)),
        None => Ok(table),
    }
}
