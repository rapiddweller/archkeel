// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The `declarations` object of a contract (`ContractDeclarations` in `ir/model.py`).

use crate::model::{ComponentLabel, Package, Selector};
use crate::model_uml::Target;
use crate::premises::DeclaredPremise;
use crate::trojan_horse_reach::TrojanHorseReach;
use crate::window_patterns::WindowPattern;

closed_enum!(
    /// How long a compatibility entry stays.
    Lifetime {
        /// The entry stays.
        Permanent,
        /// The entry stays until a migration ends.
        Migration,
    }
);

record!(
    pub(crate),
    /// A compatibility module that forwards to its target (`CompatibilityShim`).
    Compat {
        /// The module that the entry names.
        module: Package,
        /// The selector of the modules that the rule names as the other side.
        target: Package,
        /// Whether the entry is permanent or for a migration.
        lifetime: Lifetime,
    }
);

closed_enum!(
    /// The name of a measure budget.
    BudgetName {
        /// The edges that lie in a cycle.
        CycleEdges,
        /// The imports of a private name across components.
        PrivateCrossings,
        /// The positions without a type.
        TypingPositions,
        /// The calls with no proven target.
        CallsUnresolved,
        /// The accesses to a private member that no type proves.
        UntypedPrivateAccesses,
        /// The positions that the collector does not read.
        UnknownPositions,
    }
);

impl BudgetName {
    /// The contract word for this measure.
    pub fn word(self) -> String {
        crate::words::spelling(&self)
    }
}

record!(
    pub(crate),
    /// A budget for one measure.
    MeasurementBudget {
        /// The name as written.
        name: BudgetName,
        /// Where the item comes from.
        provenance: Vec<String>,
    }
);

record!(
    pub(crate),
    /// A budget for the names of one facade.
    FacadeBudget {
        /// The component that is required.
        component: ComponentLabel,
        /// The most names that the budget accepts.
        max_names: u64,
        /// Where the item comes from.
        provenance: Vec<String>,
    }
);

record!(
    pub(crate),
    /// A budget for the names that one component imports from another.
    CouplingBudget {
        /// The selector of the modules that the rule judges.
        source: ComponentLabel,
        /// The selector of the modules that the rule names as the other side.
        target: ComponentLabel,
        /// The most names that the budget accepts.
        max_names: u64,
        /// Where the item comes from.
        provenance: Vec<String>,
    }
);

record!(
    pub(crate),
    /// The declarations. `None` keeps a list that the contract does not name out of the bytes.
    Declarations {
        /// The declared reach of each trojan horse site (AD-664); an empty list is not written.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        trojan_horse_reach: Vec<TrojanHorseReach>,
        /// The decisions on finite sets of open windows.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        window_patterns: Vec<WindowPattern>,
        /// True when the contract spells the key or the field with the deprecated word `door`.
        #[serde(skip)]
        deprecated_spelling: bool,
        /// The premises that the contract declares (AD-764); an empty list is not written.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        premises: Vec<DeclaredPremise>,
        /// The names of the public API.
        public_api: Vec<Selector>,
        /// Where the public API comes from.
        public_api_provenance: Vec<String>,
        /// The entries that stay for compatibility.
        compat: Vec<Compat>,
        /// The budgets of the measures.
        measurement_budgets: Vec<MeasurementBudget>,
        /// The budgets of the names of a facade.
        #[serde(skip_serializing_if = "Option::is_none")]
        facade_budgets: Option<Vec<FacadeBudget>>,
        /// The budgets of the coupling between two components.
        #[serde(skip_serializing_if = "Option::is_none")]
        coupling_budgets: Option<Vec<CouplingBudget>>,
        /// The declared UML target.
        #[serde(skip_serializing_if = "Option::is_none")]
        uml: Option<Target>,
        /// Presence of declaration lists that the parser normalizes to empty.
        #[serde(skip)]
        presence: DeclarationPresence,
    }
);

record!(
    pub(crate),
    /// The presence of normalized declaration lists.
    DeclarationPresence {
        /// The public API list was written.
        public_api: bool,
        /// The public API provenance list was written.
        public_api_provenance: bool,
        /// The compatibility list was written.
        compat: bool,
        /// The measurement budget list was written.
        measurement_budgets: bool,
        /// The premises list was written.
        premises: bool,
        /// The window patterns list was written.
        window_patterns: bool,
        /// The current reach list was written.
        trojan_horse_reach: bool,
        /// The deprecated reach list was written.
        door_reach: bool,
    }
);
