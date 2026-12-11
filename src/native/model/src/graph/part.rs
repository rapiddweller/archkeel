// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Explicit part provenance of the existing joined graph.

use super::Graph;

impl Graph {
    /// Retain the explicitly supplied system part of each module.
    pub fn with_part(mut self, part: &str) -> Self {
        if !self.joined {
            for (_, module) in self.modules.iter() {
                let stated = (!part.trim().is_empty()).then(|| part.to_owned());
                self.module_parts
                    .entry(module.name().to_owned())
                    .and_modify(|known| {
                        if *known != stated {
                            *known = None;
                        }
                    })
                    .or_insert(stated);
            }
        }
        self
    }

    /// The recorded part of a module, when known and unambiguous.
    pub fn part_of_module(&self, module: &str) -> Option<&str> {
        self.module_parts.get(module).and_then(Option::as_deref)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::join::tests::{first, other_profile};
    use crate::graph_join::JoinRefusal;

    #[test]
    fn module_part_is_explicit_and_survives_the_existing_join() {
        let one = first();
        let name = one.modules.iter().next().unwrap().1.name().to_owned();
        assert_eq!(one.part_of_module(&name), None);
        let one = one.with_part("first");
        assert_eq!(one.part_of_module(&name), Some("first"));
        assert_eq!(
            first()
                .with_part("first")
                .with_part("other")
                .part_of_module(&name),
            None
        );
        let two = other_profile("python", "py.main").with_part("second");
        let joined = Graph::join(vec![one, two]).expect("parts join");
        assert_eq!(joined.part_of_module(&name), Some("first"));
        assert_eq!(joined.part_of_module("py.main"), Some("second"));
        assert_eq!(joined.part_of_module("absent"), None);
        let same_profile = Graph::join(vec![
            first().with_part("first"),
            other_profile("", "other.main").with_part("second"),
        ])
        .expect("same profile joins");
        assert_eq!(same_profile.part_of_module(&name), Some("first"));
        assert_eq!(same_profile.part_of_module("other.main"), Some("second"));
        let collision = Graph::join(vec![
            other_profile("python", "same").with_part("first"),
            other_profile("rust", "same").with_part("second"),
        ]);
        assert!(matches!(
            collision,
            Err(JoinRefusal::DuplicateModule { .. })
        ));
    }
}
