// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Declared scan scope and empty configuration stubs (OD-4). One declared language per scan. Only
//! a TypeScript declaration can carry a project file.

use crate::config::{invalid, Refused};
use archkeel_facts::envelope::Profile;
use archkeel_facts::language::Language;
use toml::{Table, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DeclaredLanguage {
    Default(Language),
    TypeScriptProject(String),
}

pub(crate) fn foreign_project_file() -> Refused {
    invalid("scan.tsconfig is only valid when scan.language is typescript")
}

impl DeclaredLanguage {
    pub(crate) fn new(language: Language, project: Option<&str>) -> Result<Self, Refused> {
        match (language, project) {
            (language, None) => Ok(Self::Default(language)),
            (Language::TypeScript, Some(file)) => Ok(Self::TypeScriptProject(file.to_owned())),
            (_, Some(_)) => Err(foreign_project_file()),
        }
    }

    pub(crate) fn as_language(&self) -> Language {
        match self {
            Self::Default(language) => *language,
            Self::TypeScriptProject(_) => Language::TypeScript,
        }
    }

    pub(crate) fn as_str(&self) -> &'static str {
        self.as_language().as_str()
    }
}

/// Scan settings declared in a contract node or derived from deterministic project evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeclaredScan {
    pub(crate) language: DeclaredLanguage,
    pub(crate) roots: Vec<String>,
    pub(crate) namespace: String,
}

impl DeclaredScan {
    pub(crate) fn from_tuple(
        scan: Option<(&str, &[String], &str, Option<&str>)>,
    ) -> Result<Option<DeclaredScan>, Refused> {
        scan.map(|(language, roots, namespace, project)| {
            Ok(DeclaredScan {
                language: DeclaredLanguage::new(scan_profile(language)?.language(), project)?,
                roots: roots.to_vec(),
                namespace: namespace.to_owned(),
            })
        })
        .transpose()
    }
}

/// The profile of a language name. The name exists as text only in `archkeel.toml` and
/// `.archkeel.json`; an unknown name is refused here.
pub(crate) fn scan_profile(name: &str) -> Result<Profile, Refused> {
    Profile::ALL
        .iter()
        .copied()
        .find(|profile| profile.language_name() == name)
        .ok_or_else(|| {
            let names = Profile::ALL
                .iter()
                .map(|profile| profile.language_name())
                .collect::<Vec<_>>()
                .join(", ");
            invalid(&format!("scan.language must be one of {names}"))
        })
}

/// True when `payload` is a valid TOML file whose only table is an empty `[scan]` placeholder
/// (optionally containing only the shell's `root` locator) with no measurement settings.
pub(crate) fn is_empty_scan_stub(payload: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(payload) else {
        return false;
    };
    let Ok(raw) = text.parse::<Table>() else {
        return false;
    };
    if raw.len() != 1 {
        return false;
    }
    let Some(Value::Table(scan)) = raw.get("scan") else {
        return false;
    };
    scan.is_empty() || (scan.len() == 1 && scan.contains_key("root"))
}
