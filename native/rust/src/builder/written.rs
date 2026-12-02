// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::BTreeSet;

use archkeel_facts::door::{UnresolvedCause, Use, WrittenSites};

use crate::builder::Builder;
use crate::modules::Index;
use crate::site::Site;
use crate::tree::Module;
use archkeel_snapshot::paths::dirname;

impl Builder {
    pub(crate) fn written_sites(
        &mut self,
        index: &Index<'_>,
        modules: &[Module],
        orphans: &[String],
    ) -> WrittenSites {
        let selected = modules.iter().map(|module| module.rel.as_str()).collect();
        let mut facts = std::mem::take(&mut self.type_reach);
        let mut result = WrittenSites {
            unavailable: self.facts_missing,
            complete: !facts.is_empty(),
            configurations: Vec::new(),
        };
        let mut examined = BTreeSet::new();
        for facts in &mut facts {
            let written = std::mem::take(&mut facts.written);
            examined.extend(written.examined().map(str::to_owned));
            let (configuration, complete) = written.resolve(
                facts.configuration.as_deref().unwrap_or_default(),
                &selected,
                |name, file| index.compiler_owner(name, file),
                |file, line, column, end_line| {
                    self.cite(
                        file,
                        &Site {
                            line,
                            column,
                            end_line,
                            excerpt: String::new(),
                        },
                    )
                },
            );
            result.complete &= complete;
            result.configurations.push(configuration);
        }
        self.type_reach = facts;
        // A gated module that no configuration compiled has no written site. It is a measured gap of
        // that module, never an empty and passing inventory (AD-2260, rule 12).
        let unbuilt: Vec<_> = modules
            .iter()
            .filter(|module| module.gated && !examined.contains(&module.rel))
            .collect();
        for module in unbuilt {
            let evidence = self.cite(
                &module.rel,
                &Site {
                    line: 1,
                    column: 0,
                    end_line: 1,
                    excerpt: module.gates.as_ref().map_or_else(
                        || "cfg".to_owned(),
                        |gates| format!("cfg: {}", gates.join(", ")),
                    ),
                },
            );
            if let Some(first) = result.configurations.first_mut() {
                first.sites.push(archkeel_facts::door::Site {
                    source: module.module.clone(),
                    evidence,
                    identity: None,
                    used: Use::Unresolved(UnresolvedCause::OutsideConfiguration),
                });
                first.sites.sort_unstable();
            }
        }
        // A file in no module tree has no module. Its nearest module by directory holds the rules that
        // read that scope.
        for rel in orphans {
            let nearest = modules
                .iter()
                .filter(|module| within(rel, dirname(&module.rel)))
                .max_by_key(|module| dirname(&module.rel).len());
            let (Some(owner), Some(first)) = (nearest, result.configurations.first_mut()) else {
                result.complete = false;
                continue;
            };
            let evidence = self.cite(
                rel,
                &Site {
                    line: 1,
                    column: 0,
                    end_line: 1,
                    excerpt: String::new(),
                },
            );
            first.sites.push(archkeel_facts::door::Site {
                source: owner.module.clone(),
                evidence,
                identity: None,
                used: Use::Unresolved(UnresolvedCause::OutsideModuleTree),
            });
            first.sites.sort_unstable();
        }
        result
    }
}

fn within(path: &str, directory: &str) -> bool {
    directory.is_empty() || path.starts_with(&format!("{directory}/"))
}
