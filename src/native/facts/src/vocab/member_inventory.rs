// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The kinds and completeness of members in an inventory.

closed! {
    /// The members that a member inventory lists (`facts.MemberKind`).
    pub enum MemberKind {
        /// The members are attributes.
        Attribute = "attribute",
        /// The members are methods.
        Method = "method",
    }
}

closed! {
    /// Whether a member inventory lists every member (`facts.InventoryStatus`).
    pub enum InventoryStatus {
        /// The inventory lists every member.
        Complete = "complete",
        /// The inventory may miss members.
        Partial = "partial",
    }
}
