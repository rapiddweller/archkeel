// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The fate table for every field of the marker-6 grammar types (AD-3405).

/// What the projection does with one field of the marker-6 types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    /// The Eval projection carries the field.
    Projected,
    /// The projection drops the field and no check reads it yet: the contract names a hold with this capability.
    Held(&'static str),
}

/// The capability of signature holds. Eval retires only the projected active signatures.
pub const SIGNATURE_CAPABILITY: &str = "S8 signature conformity";
const SIGNATURE: Fate = Fate::Held(SIGNATURE_CAPABILITY);
const MEMBER: Fate = Fate::Held("S8 member conformity");
/// The lifecycle of a planned declaration needs separate evidence.
pub(crate) const LIFECYCLE_CAPABILITY: &str = "S6 lifecycle";
const LAYOUT: Fate = Fate::Held("S4 layout");

/// The fate of every field of the marker-6 types, keyed `Type.field` as in the generated schema. One
/// table: a hold is derived from it, and a test fails when a field of the types has no entry here.
pub(crate) const FIELDS: &[(&str, Fate)] = &[
    ("ChildNode.constants", Fate::Projected),
    ("ChildNode.decided_by", Fate::Projected),
    ("ChildNode.forbidden_responsibilities", Fate::Projected),
    ("ChildNode.id", Fate::Projected),
    ("ChildNode.layer", Fate::Projected),
    ("ChildNode.lifecycle", Fate::Projected),
    ("ChildNode.modules", Fate::Projected),
    ("ChildNode.owns", Fate::Projected),
    ("ChildNode.provides", Fate::Projected),
    ("ChildNode.requires", Fate::Projected),
    ("ChildNode.responsibilities", Fate::Projected),
    ("ChildNode.scan", Fate::Projected),
    ("ChildNode.schema", Fate::Projected),
    ("ChildNode.types", Fate::Projected),
    ("ChildScan.language", Fate::Projected),
    ("ChildScan.namespace", Fate::Projected),
    ("ChildScan.roots", Fate::Projected),
    ("ChildScan.tsconfig", Fate::Projected),
    ("RootNode.constants", Fate::Projected),
    ("RootNode.contract_mode", Fate::Projected),
    ("RootNode.decided_by", Fate::Projected),
    ("RootNode.declarations", Fate::Projected),
    ("RootNode.forbidden_responsibilities", Fate::Projected),
    ("RootNode.id", Fate::Projected),
    ("RootNode.layer", Fate::Projected),
    ("RootNode.lifecycle", Fate::Projected),
    ("RootNode.modules", Fate::Projected),
    ("RootNode.owns", Fate::Projected),
    ("RootNode.provides", Fate::Projected),
    ("RootNode.requires", Fate::Projected),
    ("RootNode.responsibilities", Fate::Projected),
    ("RootNode.rules", Fate::Projected),
    ("RootNode.scan", Fate::Projected),
    ("RootNode.schema", Fate::Projected),
    ("RootNode.types", Fate::Projected),
    ("Interface.id", Fate::Projected),
    ("Interface.operations", Fate::Projected),
    ("Interface.uses", MEMBER),
    ("Operation.name", Fate::Projected),
    ("Operation.binding", Fate::Projected),
    ("Operation.lifecycle", Fate::Projected),
    ("Operation.async", SIGNATURE),
    ("Operation.signature", SIGNATURE),
    ("Operation.errors", SIGNATURE),
    ("Signature.parameters", SIGNATURE),
    ("Signature.returns", SIGNATURE),
    ("Parameter.name", SIGNATURE),
    ("Parameter.omittable", SIGNATURE),
    ("Parameter.type", SIGNATURE),
    ("Optional.optional", SIGNATURE),
    ("List.list", SIGNATURE),
    ("SetOf.set", SIGNATURE),
    ("Map_.map", SIGNATURE),
    ("ResultOf.result", SIGNATURE),
    ("Tuple.tuple", SIGNATURE),
    ("DataType.binding", Fate::Projected),
    ("DataType.reference", Fate::Projected),
    // `DataType.kind` carries the normative `opaque` member-access rule (SM15), which Eval does not check yet.
    ("DataType.kind", MEMBER),
    ("DataType.lifecycle", Fate::Projected),
    ("DataType.name", Fate::Projected),
    ("DataType.fields", MEMBER),
    ("DataType.open_fields", Fate::Projected),
    ("DataType.projection", Fate::Projected),
    ("DataType.values", MEMBER),
    ("DataType.methods", MEMBER),
    ("Field.name", MEMBER),
    ("Field.omittable", MEMBER),
    ("Field.type", MEMBER),
    ("Variant.fields", MEMBER),
    ("Variant.name", MEMBER),
    ("Constant.binding", Fate::Projected),
    ("Constant.lifecycle", Fate::Projected),
    ("Constant.name", Fate::Projected),
    ("Constant.type", Fate::Held("S8 constant type")),
    ("Grant.component", Fate::Projected),
    ("Grant.constants", Fate::Projected),
    ("Grant.decided_by", Fate::Projected),
    ("Grant.lifecycle", Fate::Projected),
    ("Grant.modules", Fate::Projected),
    ("Grant.obligation", Fate::Held("X9 obligation")),
    ("Grant.rationale", Fate::Projected),
    ("Grant.through", Fate::Projected),
    ("Grant.types", Fate::Projected),
    ("Grant.uses", MEMBER),
    ("Use.members", MEMBER),
    ("Use.projection", MEMBER),
    ("Use.type", MEMBER),
    // Read by the node walk of the tree reader (directory_tree.rs), which skips the directories; no rule reads it.
    ("Scan.exclude", Fate::Projected),
    ("Scan.language", Fate::Projected),
    ("Scan.namespace", Fate::Projected),
    ("Scan.roots", Fate::Projected),
    ("Scan.tsconfig", Fate::Projected),
    ("Position.id", LAYOUT),
    ("Position.x", LAYOUT),
    ("Position.y", LAYOUT),
    ("LayoutFile.positions", LAYOUT),
    ("LayoutFile.schema", LAYOUT),
];

/// The capability of a field that the projection drops, `None` for a projected field.
pub(crate) fn held(field: &str) -> Option<&'static str> {
    FIELDS
        .iter()
        .find(|(name, _)| *name == field)
        .and_then(|(_, fate)| match fate {
            Fate::Held(capability) => Some(*capability),
            Fate::Projected => None,
        })
}
