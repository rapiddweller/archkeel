// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The contract schema versions and the version where each feature starts
//! (`ir/contract_version.py`).

use serde::{Deserialize, Serialize};

use crate::words::{spelling, value_of};

macro_rules! versions {
    ($($(#[$meta:meta])* $variant:ident),+ $(,)?) => {
        /// A contract schema version, in order of contract evolution.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum ContractVersion {
            $($(#[$meta])* $variant),+
        }

        impl ContractVersion {
            /// Each accepted schema version in order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
        }
    };
}

versions! {
    /// Contract schema 2.1.0.
    #[serde(rename = "2.1.0")]
    V2_1,
    /// Contract schema 2.2.0.
    #[serde(rename = "2.2.0")]
    V2_2,
    /// Contract schema 2.3.0.
    #[serde(rename = "2.3.0")]
    V2_3,
    /// Contract schema 2.4.0.
    #[serde(rename = "2.4.0")]
    V2_4,
    /// Contract schema 3.0.0.
    #[serde(rename = "3.0.0")]
    V3_0,
    /// Contract schema 3.1.0.
    #[serde(rename = "3.1.0")]
    V3_1,
    /// Contract schema 3.2.0.
    #[serde(rename = "3.2.0")]
    V3_2,
    /// Contract schema 3.3.0.
    #[serde(rename = "3.3.0")]
    V3_3,
    /// Contract schema 3.4.0.
    #[serde(rename = "3.4.0")]
    V3_4,
    /// Contract schema 3.5.0.
    #[serde(rename = "3.5.0")]
    V3_5,
    /// Contract schema 3.6.0.
    #[serde(rename = "3.6.0")]
    V3_6,
    /// Contract schema 3.7.0.
    #[serde(rename = "3.7.0")]
    V3_7,
    /// Contract schema 3.8.0.
    #[serde(rename = "3.8.0")]
    V3_8,
    /// Contract schema 3.9.0.
    #[serde(rename = "3.9.0")]
    V3_9,
    /// Contract schema 3.10.0.
    #[serde(rename = "3.10.0")]
    V3_10,
    /// Contract schema 3.11.0.
    #[serde(rename = "3.11.0")]
    V3_11,
    /// Contract schema 3.12.0.
    #[serde(rename = "3.12.0")]
    V3_12,
    /// Contract schema 3.13.0.
    #[serde(rename = "3.13.0")]
    V3_13,
    /// Contract schema 3.14.0.
    #[serde(rename = "3.14.0")]
    V3_14,
    /// Contract schema 3.15.0.
    #[serde(rename = "3.15.0")]
    V3_15,
    /// Contract schema 3.16.0.
    #[serde(rename = "3.16.0")]
    V3_16,
    /// Contract schema 3.17.0.
    #[serde(rename = "3.17.0")]
    V3_17,
    /// Contract schema 3.18.0.
    #[serde(rename = "3.18.0")]
    V3_18,
    /// Contract schema 3.19.0.
    #[serde(rename = "3.19.0")]
    V3_19,
    /// Contract schema 3.20.0.
    #[serde(rename = "3.20.0")]
    V3_20,
    /// Contract schema 3.21.0.
    #[serde(rename = "3.21.0")]
    V3_21,
    /// Contract schema 3.22.0.
    #[serde(rename = "3.22.0")]
    V3_22,
    /// Contract schema 3.23.0.
    #[serde(rename = "3.23.0")]
    V3_23,
    /// Contract schema 3.24.0.
    #[serde(rename = "3.24.0")]
    V3_24,
    /// Contract schema 3.25.0.
    #[serde(rename = "3.25.0")]
    V3_25,
    /// Contract schema 3.26.0.
    #[serde(rename = "3.26.0")]
    V3_26,
}

/// The version of its spelling, or `None` for an unknown spelling.
pub(crate) fn version_of(text: &str) -> Option<ContractVersion> {
    value_of(text)
}

/// The spelling of a version, as the contract writes it.
pub(crate) fn version_text(version: ContractVersion) -> String {
    spelling(&version)
}

/// A contract feature that the parser checks against the declared version.
#[derive(Clone, Copy)]
pub(crate) enum Feature {
    Uml,
    Layers,
    PlannedComponentOwner,
    ModuleSelectors,
    ImportNamespaces,
    ModuleObjectGrants,
    CallOwner,
    BoundedNumericOperand,
    ProtocolDeclarations,
    ForbiddenCallArgument,
    ConstructSelector,
    SourceOwnership,
    GuardedEffect,
    Catalog,
    TrojanHorseReach,
    ConstantLoad,
    UnusedPublic,
    Premises,
    SourceSymbolOnly,
    TrojanHorseName,
    IndirectDependency,
    RustTypeReach,
    UserCode,
    WindowApproval,
    WindowPatterns,
    FileSize,
}

/// The first version that holds the feature (`_FEATURE_START`).
pub(crate) fn start(feature: Feature) -> ContractVersion {
    match feature {
        Feature::Uml => ContractVersion::V2_2,
        Feature::Layers => ContractVersion::V2_3,
        Feature::PlannedComponentOwner => ContractVersion::V2_4,
        Feature::ModuleSelectors => ContractVersion::V3_4,
        Feature::ImportNamespaces => ContractVersion::V3_5,
        Feature::ModuleObjectGrants => ContractVersion::V3_6,
        Feature::CallOwner => ContractVersion::V3_7,
        Feature::BoundedNumericOperand => ContractVersion::V3_8,
        Feature::ProtocolDeclarations => ContractVersion::V3_9,
        Feature::ForbiddenCallArgument => ContractVersion::V3_10,
        Feature::ConstructSelector => ContractVersion::V3_11,
        Feature::SourceOwnership => ContractVersion::V3_12,
        Feature::GuardedEffect => ContractVersion::V3_13,
        Feature::Catalog => ContractVersion::V3_14,
        Feature::TrojanHorseReach => ContractVersion::V3_15,
        Feature::ConstantLoad => ContractVersion::V3_18,
        Feature::UnusedPublic => ContractVersion::V3_16,
        Feature::Premises => ContractVersion::V3_17,
        Feature::SourceSymbolOnly => ContractVersion::V3_19,
        Feature::TrojanHorseName => ContractVersion::V3_20,
        Feature::IndirectDependency => ContractVersion::V3_21,
        Feature::RustTypeReach => ContractVersion::V3_22,
        Feature::UserCode => ContractVersion::V3_23,
        Feature::WindowApproval => ContractVersion::V3_24,
        Feature::WindowPatterns => ContractVersion::V3_25,
        Feature::FileSize => ContractVersion::V3_26,
    }
}

/// `supports_feature`: read and write use the same rule.
pub(crate) fn supports(version: ContractVersion, feature: Feature) -> bool {
    version >= start(feature)
}
