// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The typed and closed contract. Each type holds what the Python dataclass of the same name in
//! `ir/model.py` holds, so the canonical bytes come from the same values.
//!
//! The fields are private to the crate and each has a read accessor. So a `Contract` and each value
//! in it come only from `parse`: a caller cannot build or change one.

use serde::Deserialize;
use sha2::{Digest, Sha256};

pub(crate) use crate::macros::{wrap_all, Wrap};

text_type!(
    pub(crate),
    /// The id of a contract item: a component or a rule.
    #[derive(Deserialize)]
    ItemId
);
text_type!(
    pub(crate),
    /// The label of a component. A `requires` entry and a rule name a component by its label.
    ComponentLabel
);
text_type!(
    pub(crate),
    /// A package or a module that a component owns: dotted names.
    Package
);
text_type!(
    pub(crate),
    /// A module selector of a rule or of an interface: a prefix, an exact module or `module:Name`.
    Selector
);
text_type!(
    pub(crate),
    /// The SHA-256 of bytes in lower-case hex.
    ContractDigest
);

impl ContractDigest {
    pub(crate) fn of_bytes(bytes: &[u8]) -> Self {
        let digest = Sha256::digest(bytes);
        Self(digest.iter().map(|byte| format!("{byte:02x}")).collect())
    }
}

closed_enum!(
    /// Who decided a component, an edge or a rule.
    DecidedBy {
        /// The architect decided it.
        Architect,
        /// An agent decided it.
        Agent,
    }
);

pub use crate::node6_declarations::Lifecycle;

record!(
    pub(crate),
    /// One component that its owner can import, and the reason (AD-32).
    Requirement {
        /// The component that may be imported.
        component: ComponentLabel,
        /// Why the item exists, as the contract states it.
        rationale: String,
        /// The explicitly granted operation, module and constant ports.
        through: Vec<Selector>,
        /// The subset of `through` that requires evidence of a constant kind.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        constant_bindings: Vec<String>,
        /// The declared `interface.operation` names from `grant.through`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        granted_operations: Vec<String>,
        /// The narrowed provider type bindings permitted by this grant.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        type_bindings: Vec<String>,
        /// The declared provider type members that the consumer may use (`grant.uses`).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        uses: Vec<crate::MemberUse>,
        /// True when the grant carries `obligation: "required"`.
        #[serde(default, skip_serializing_if = "is_false")]
        required: bool,
        /// Who decided it.
        #[serde(skip_serializing_if = "Option::is_none")]
        decided_by: Option<DecidedBy>,
    }
);

impl Requirement {
    /// Explicit operations and module ports that can also authorize member access.
    pub fn operation_and_module_ports(&self) -> impl Iterator<Item = &Selector> {
        self.through.iter().filter(|port| {
            !self
                .constant_bindings
                .iter()
                .any(|binding| binding == port.as_text())
        })
    }

    /// Every effective selector permitted by this grant: explicitly granted operation and module
    /// selectors and constant bindings (`through`) together with narrowed provider type bindings.
    pub fn effective_selectors(&self) -> impl Iterator<Item = &str> + '_ {
        self.through
            .iter()
            .map(Selector::as_text)
            .chain(self.type_bindings.iter().map(String::as_str))
    }
}

record!(
    pub(crate),
    /// One component. An absent optional field stays absent in the canonical bytes.
    Component {
        /// The id of the component.
        id: ItemId,
        /// The name that a person reads.
        label: ComponentLabel,
        /// What the element is responsible for.
        responsibilities: Vec<String>,
        /// What the component must not do.
        forbidden_responsibilities: Vec<String>,
        /// The components that this one may import.
        #[serde(skip_serializing_if = "Option::is_none")]
        requires: Option<Vec<Requirement>>,
        /// The selectors of the public surface.
        #[serde(skip_serializing_if = "Option::is_none")]
        public: Option<Vec<Selector>>,
        /// The selectors of the planned surface.
        #[serde(skip_serializing_if = "Option::is_none")]
        planned: Option<Vec<Selector>>,
        /// Who decided it.
        #[serde(skip_serializing_if = "Option::is_none")]
        decided_by: Option<DecidedBy>,
        /// Empty when the contract declares no exact module.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        exact_modules: Vec<Package>,
        /// The layer of the component.
        #[serde(skip_serializing_if = "Option::is_none")]
        layer: Option<String>,
        /// The lifecycle of the component.
        #[serde(skip_serializing_if = "Option::is_none")]
        lifecycle: Option<Lifecycle>,
        /// The derived repository-relative directory, when assembled from a directory tree.
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// The scan settings that this component declares.
        #[serde(skip_serializing_if = "Option::is_none")]
        scan: Option<crate::ScanScope>,
    }
);

impl Component {
    /// The component id, or the directory name / label when no id is set.
    pub fn display_name(&self) -> &str {
        // Prefer the explicit contract id over the directory basename so e.g. `src/archkeel` (id "shell") displays as "shell".
        let id = self.id.as_text();
        if !id.is_empty() {
            return id;
        }
        self.path
            .as_deref()
            .and_then(|path| path.rsplit('/').find(|name| !name.is_empty()))
            .unwrap_or(self.label.as_text())
    }
}

closed_enum!(
    /// The rule kinds of the grammar (`ArchitectureRuleKind`).
    RuleKind {
        /// A rule on the physical line count of a file.
        FileSize,
        /// A rule on an import that is forbidden.
        ForbiddenDependency,
        /// A rule on a written construct that is forbidden.
        ForbiddenConstruct,
        /// A rule on where an external dependency may be imported.
        ExternalDependencyScope,
        /// A rule that each module has one owner.
        CompleteAssignment,
        /// A rule on the children of a root.
        RootLayout,
        /// A rule that each external import is declared.
        CompleteExternalScope,
        /// A rule that each import is a declared requirement.
        CompleteRequires,
        /// A rule on the order of layers.
        LayerOrder,
        /// A rule that no cycle exists.
        NoComponentCycles,
        /// A rule on what an interface exposes.
        InterfaceBoundary,
        /// A rule that siblings do not import each other.
        SiblingIsolation,
        /// A rule that each public name of a component has a user in another component.
        UnusedPublic,
        /// A rule that a declared signature agrees with the measured signature.
        SignatureConformity,
    }
);

record!(
    pub(crate),
    /// The fields that each rule holds.
    RuleHead {
        /// The id of the item, unique in the contract.
        id: ItemId,
        /// Why the item exists, as the contract states it.
        rationale: String,
        /// Where the item comes from.
        provenance: Vec<String>,
        /// Who decided it.
        decided_by: DecidedBy,
    }
);

impl Component {
    /// This component bound to the directory of its contract file (`""` is the repository root).
    #[must_use]
    pub fn in_directory(&self, directory: &str) -> Component {
        Component {
            path: Some(directory.to_owned()),
            ..self.clone()
        }
    }

    /// This component with the modules it owns replaced by exactly these. A directory
    /// contract owns what its files hold: the model lists those modules from the files of the reply
    /// (slice S5a). A prefix would also claim a module of another directory that shares it.
    #[must_use]
    pub fn claiming(&self, modules: &[String]) -> Component {
        Component {
            exact_modules: wrap_all(modules.to_vec()),
            ..self.clone()
        }
    }
}

closed_enum!(
    /// How a selector matches a name.
    SelectorMatch {
        /// The selector matches the name and what is below it.
        Prefix,
        /// The selector matches the name only.
        Exact,
    }
);

closed_enum!(
    /// What the target of a dependency rule is.
    TargetKind {
        /// A module.
        Module,
        /// The namespace that an import binds.
        ImportNamespace,
    }
);

record!(
    pub(crate),
    /// A rule that forbids an import of the target.
    ForbiddenDependency {
        /// The id, rationale, provenance and decider that every rule holds.
        head: RuleHead,
        /// The selector of the modules that the rule judges.
        source: Selector,
        /// The selector of the modules that the rule names as the other side.
        target: Selector,
        /// True when an import under `TYPE_CHECKING` counts.
        include_type_checking: bool,
        /// The imported name that the rule forbids.
        #[serde(skip_serializing_if = "Option::is_none")]
        target_symbol: Option<String>,
        /// True when the rule reads written names, not inferred receiver types or execution.
        #[serde(skip_serializing_if = "is_false")]
        source_symbol_only: bool,
        /// The sources that the rule excepts by prefix.
        allowed_sources: Vec<Selector>,
        /// Whether the source selector matches by prefix or by exact name.
        #[serde(skip_serializing_if = "is_prefix")]
        source_match: SelectorMatch,
        /// Whether the target selector matches by prefix or by exact name.
        #[serde(skip_serializing_if = "is_prefix")]
        target_match: SelectorMatch,
        /// Whether the target is a module or an import namespace.
        #[serde(skip_serializing_if = "is_module")]
        target_kind: TargetKind,
        /// True when a path of imports through other modules also breaks the rule.
        #[serde(skip_serializing_if = "is_false")]
        indirect: bool,
        /// The presence of optional rule fields in the source.
        #[serde(skip)]
        presence: DependencyPresence,
    }
);

record!(
    pub(crate),
    /// A rule on where an external dependency may be imported.
    ExternalDependencyScope {
        /// The id, rationale, provenance and decider that every rule holds.
        head: RuleHead,
        /// The external dependency that the rule names.
        dependency: Selector,
        /// The sources that the rule excepts by prefix.
        allowed_sources: Vec<Selector>,
        /// The sources that the rule excepts by exact name.
        exact_sources: Vec<Selector>,
        /// Whether the optional source lists are present.
        #[serde(skip)]
        sources_presence: SourceListsPresence,
    }
);

record!(
    pub(crate),
    /// Presence of the optional source lists.
    SourceListsPresence {
        /// The prefix source list was written.
        allowed: bool,
        /// The exact source list was written.
        exact: bool,
    }
);

record!(
    pub(crate),
    /// Presence of the optional dependency rule fields.
    DependencyPresence {
        /// The target symbol field presence.
        target_symbol: crate::node::FieldPresence,
        /// The source symbol flag was written.
        source_symbol_only: bool,
        /// The allowed source list was written.
        allowed_sources: bool,
        /// The source match was written.
        source_match: bool,
        /// The target match was written.
        target_match: bool,
        /// The target kind was written.
        target_kind: bool,
        /// The indirect flag was written.
        indirect: bool,
    }
);

record!(
    pub(crate),
    /// `complete_assignment` and `complete_external_scope`: a rule over one source prefix.
    SourceRule {
        /// The id, rationale, provenance and decider that every rule holds.
        head: RuleHead,
        /// The selector of the modules that the rule judges.
        source: Selector,
    }
);

record!(
    pub(crate),
    /// A rule on the children of a root.
    RootLayout {
        /// The id, rationale, provenance and decider that every rule holds.
        head: RuleHead,
        /// The root contract.
        root: Selector,
        /// The children that the root may have.
        allowed_children: Vec<Selector>,
    }
);

record!(
    pub(crate),
    /// A rule that each import is a declared requirement.
    CompleteRequires {
        /// The id, rationale, provenance and decider that every rule holds.
        head: RuleHead,
        /// True when an import under `TYPE_CHECKING` counts.
        include_type_checking: bool,
        /// Whether the source states the type-checking field.
        #[serde(skip)]
        include_type_checking_present: bool,
    }
);

record!(
    pub(crate),
    /// A rule that the declared signature of each selected operation agrees with the measured one.
    SignatureConformity {
        /// The id, rationale, provenance and decider that every rule holds.
        head: RuleHead,
    }
);

record!(
    pub(crate),
    /// A rule on the order of layers.
    LayerOrder {
        /// The id, rationale, provenance and decider that every rule holds.
        head: RuleHead,
        /// The layers from top to bottom.
        layers: Vec<String>,
        /// The components that the rule names.
        #[serde(skip_serializing_if = "Option::is_none")]
        components: Option<Vec<ComponentLabel>>,
    }
);

closed_enum!(
    /// The level at which a cycle rule looks.
    CycleLevel {
        /// The cycles between components.
        Component,
        /// The cycles between modules.
        Module,
    }
);

record!(
    pub(crate),
    /// A rule that no cycle exists.
    NoComponentCycles {
        /// The id, rationale, provenance and decider that every rule holds.
        head: RuleHead,
        /// The level at which the rule looks for cycles.
        #[serde(skip_serializing_if = "is_component")]
        level: CycleLevel,
        /// The presence of the source level field.
        #[serde(skip)]
        level_presence: crate::node::FieldPresence,
        /// The components that the rule names.
        #[serde(skip_serializing_if = "Option::is_none")]
        components: Option<Vec<ComponentLabel>>,
        /// The presence of the source component list.
        #[serde(skip)]
        components_presence: crate::node::FieldPresence,
    }
);

record!(
    pub(crate),
    /// One exact caller module can import one exact module object.
    ModuleObjectGrant {
        /// The module that holds the import.
        source_module: Selector,
        /// The module that the import reaches.
        target_module: Selector,
    }
);

record!(
    pub(crate),
    /// A rule on what an interface exposes.
    InterfaceBoundary {
        /// The id, rationale, provenance and decider that every rule holds.
        head: RuleHead,
        /// True when an import under `TYPE_CHECKING` counts.
        include_type_checking: bool,
        /// Whether the source states the type-checking field.
        #[serde(skip)]
        include_type_checking_present: bool,
        /// The module objects that the interface may expose.
        #[serde(skip_serializing_if = "Option::is_none")]
        module_object_grants: Option<Vec<ModuleObjectGrant>>,
    }
);

record!(
    pub(crate),
    /// A rule that siblings do not import each other.
    SiblingIsolation {
        /// The id, rationale, provenance and decider that every rule holds.
        head: RuleHead,
        /// The members that the rule names.
        members: Vec<Selector>,
        /// True when an import under `TYPE_CHECKING` counts.
        include_type_checking: bool,
        /// Whether the source states the type-checking field.
        #[serde(skip)]
        include_type_checking_present: bool,
    }
);

/// The defaults that the canonical bytes leave out: an absent permission keeps the amendment
/// digests of older contracts.
fn is_prefix(value: &SelectorMatch) -> bool {
    *value == SelectorMatch::Prefix
}

fn is_module(value: &TargetKind) -> bool {
    *value == TargetKind::Module
}

/// Omit an inactive rule option to preserve canonical bytes.
pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

fn is_component(value: &CycleLevel) -> bool {
    *value == CycleLevel::Component
}
