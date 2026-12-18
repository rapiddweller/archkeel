// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test builders for the model types whose fields are private. Only the `test-support` feature
//! compiles this module.
use archkeel_contract::EntityKind;

use crate::symbols::Entity;
use crate::{ComponentId, PairGap, SymbolEntity};

/// An observed symbol entity for tests that compare definition identities without a full table.
pub fn symbol_entity(id: &str, name: &str, defined: bool) -> SymbolEntity {
    let mut entity = Entity::named(id.to_owned(), EntityKind::Class, name, Vec::new());
    entity.defined = defined;
    entity
}

/// An observed pair gap between two modules, with no owners and no flags.
pub fn pair_gap(source: &str, target: &str) -> PairGap {
    PairGap {
        id: String::new(),
        source: source.to_owned(),
        target: target.to_owned(),
        observed: true,
        owners: [None, None],
        target_external: false,
        dispatch: false,
        execution: false,
        no_name_route: false,
        module_cycle: None,
        component_cycle: None,
    }
}

impl PairGap {
    /// Set whether both ends are modules of the reply.
    pub fn with_observed(mut self, observed: bool) -> Self {
        self.observed = observed;
        self
    }

    /// Set the owner of each end.
    pub fn with_owners(mut self, owners: [Option<ComponentId>; 2]) -> Self {
        self.owners = owners;
        self
    }

    /// Set whether the target module imports an external package.
    pub fn with_target_external(mut self, external: bool) -> Self {
        self.target_external = external;
        self
    }

    /// Set whether the gap is about internal dispatch only.
    pub fn with_dispatch(mut self, dispatch: bool) -> Self {
        self.dispatch = dispatch;
        self
    }

    /// Set whether only the effects of executing an impl are unknown.
    pub fn with_execution(mut self, execution: bool) -> Self {
        self.execution = execution;
        self
    }

    /// Set whether the gap hides no written source name.
    pub fn with_no_name_route(mut self, no_name_route: bool) -> Self {
        self.no_name_route = no_name_route;
        self
    }
}
