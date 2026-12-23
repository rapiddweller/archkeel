// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Settings of the linked syntax profiles, which need no external resolver.
use crate::envelope::Profile;
use serde::Serialize;

/// Java syntax collection takes no external resolver settings.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct JavaSettings {
    /// A native Discovery request also collects the written calls (AD-4465).
    #[serde(skip)]
    pub code_index: bool,
}

/// Kotlin syntax collection takes no external resolver settings.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct KotlinSettings {
    /// A native Discovery request also collects the written calls (AD-4465).
    #[serde(skip)]
    pub code_index: bool,
}

/// Keep the Git selection and the reply tied to the same request type.
pub trait SyntaxSettings {
    /// The profile of the linked parser.
    fn profile() -> Profile;
    /// File extension without the dot.
    fn extension() -> &'static str;
    /// Whether the request collects evidence for the code index.
    fn code_index(&self) -> bool;
}

impl SyntaxSettings for JavaSettings {
    fn profile() -> Profile {
        Profile::Java
    }
    fn extension() -> &'static str {
        "java"
    }
    fn code_index(&self) -> bool {
        self.code_index
    }
}

impl SyntaxSettings for KotlinSettings {
    fn profile() -> Profile {
        Profile::Kotlin
    }
    fn extension() -> &'static str {
        "kt"
    }
    fn code_index(&self) -> bool {
        self.code_index
    }
}
