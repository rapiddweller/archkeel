// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Coverage observations and window origins of a model.

use archkeel_facts::data::GapEffect;
use archkeel_facts::envelope::CollectionState;

use crate::gaps::Window;
use crate::model::Model;

impl Model {
    /// The ID supplied for the page mapping, when the mapping used it.
    pub fn static_serving_used(&self) -> Option<&str> {
        self.page_boundary.used_static_serving.as_deref()
    }

    /// The window collection state that the producer of `profile` stated, or the worst state of the run.
    pub fn window_collection(&self, profile: Option<&str>) -> Option<CollectionState> {
        let graph = match profile {
            Some(profile) => self.graph().profile_graph(profile)?,
            None => self.graph(),
        };
        graph.observed().scope_states.map(|scope| scope.windows)
    }

    /// Each observed runtime window.
    pub fn windows(&self) -> impl Iterator<Item = &Window> {
        self.graph()
            .windows()
            .values()
            .chain(self.page_boundary.windows.values())
    }

    /// The observed effects and their source IDs, including effects of runtime windows.
    pub fn effects(&self) -> impl Iterator<Item = (&str, &GapEffect)> {
        self.graph()
            .observed()
            .effect_gaps
            .iter()
            .map(|gap| (gap.id.as_str(), &gap.effect))
    }
}
