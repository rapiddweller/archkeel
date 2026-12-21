// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One declared language per scan. Only a TypeScript declaration can carry a project file.
use crate::config::{invalid, Refused};
use archkeel_facts::language::Language;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DeclaredLanguage {
    Default(Language),
    TypeScriptProject(String),
}

pub(super) fn foreign_project_file() -> Refused {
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
