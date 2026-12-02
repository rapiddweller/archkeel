// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::BTreeMap;

use archkeel_facts::door::{PlatformGap, UnresolvedCause, Use, WrittenSites};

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
            platform_coverage: Vec::new(),
        };
        let mut gates = BTreeMap::new();
        for facts in &mut facts {
            let written = std::mem::take(&mut facts.written);
            for (key, gate) in written.gates() {
                let known = gates.entry(key.clone()).or_insert((
                    gate.platform,
                    gate.test,
                    gate.cfg.clone(),
                    false,
                ));
                known.3 |= gate.built;
            }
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
        // An item that no configuration builds was not examined (AD-2406). Test code is outside the scope. A
        // platform condition is listed and holds no rule. Any other condition holds the rules over its module.
        for (key, (platform, test, cfg, built)) in gates {
            if built || test {
                continue;
            }
            if platform {
                if !selected.contains(key.file.as_str()) {
                    continue;
                }
                result.platform_coverage.push(PlatformGap {
                    file: key.file,
                    line: key.line,
                    cfg,
                });
                continue;
            }
            let Some(owner) = modules.iter().find(|module| module.rel == key.file) else {
                continue;
            };
            let evidence = self.cite(
                &key.file,
                &Site {
                    line: key.line,
                    column: key.column,
                    end_line: key.end_line,
                    excerpt: cfg,
                },
            );
            if let Some(first) = result.configurations.first_mut() {
                first.sites.push(archkeel_facts::door::Site {
                    source: owner.module.clone(),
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
