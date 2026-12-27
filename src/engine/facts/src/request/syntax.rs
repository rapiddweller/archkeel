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
    /// The one extension of this syntax profile, without the dot.
    fn extension() -> Option<&'static str> {
        let mut extensions = Self::profile().language().source_extensions();
        extensions.next().filter(|_| extensions.next().is_none())
    }
    /// Whether the request collects evidence for the code index.
    fn code_index(&self) -> bool;
}

impl SyntaxSettings for JavaSettings {
    fn profile() -> Profile {
        Profile::Java
    }
    fn code_index(&self) -> bool {
        self.code_index
    }
}

impl SyntaxSettings for KotlinSettings {
    fn profile() -> Profile {
        Profile::Kotlin
    }
    fn code_index(&self) -> bool {
        self.code_index
    }
}
