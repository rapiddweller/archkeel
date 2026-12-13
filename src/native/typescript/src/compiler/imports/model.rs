// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shared types for written import and module resolution evidence.

use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Form {
    Import,
    Reexport,
    ImportEquals,
    DynamicImport,
    ImportType,
    Require,
}

impl Form {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Reexport => "reexport",
            Self::ImportEquals => "import_equals",
            Self::DynamicImport => "dynamic_import",
            Self::ImportType => "import_type",
            Self::Require => "require",
        }
    }

    pub(super) fn runtime_call(self) -> bool {
        matches!(self, Self::DynamicImport | Self::Require)
    }
}

#[derive(Clone, Serialize)]
pub(super) struct Hop {
    pub(super) file: String,
    pub(super) symbol: String,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Target {
    Local {
        file: String,
        runtime_file: Option<String>,
        declaration_file: Option<String>,
    },
    External {
        package: String,
    },
    Builtin {
        name: String,
    },
    Unresolved {
        reason: String,
    },
}
