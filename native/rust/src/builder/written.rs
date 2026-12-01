// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::door::WrittenSites;

use crate::builder::Builder;
use crate::modules::Index;
use crate::site::Site;
use crate::tree::Module;

impl Builder {
    pub(crate) fn written_sites(&mut self, index: &Index<'_>, modules: &[Module]) -> WrittenSites {
        let selected = modules.iter().map(|module| module.rel.as_str()).collect();
        let mut facts = std::mem::take(&mut self.type_reach);
        let mut result = WrittenSites {
            unavailable: self.facts_missing,
            complete: !facts.is_empty(),
            configurations: Vec::new(),
        };
        for facts in &mut facts {
            let (configuration, complete) = std::mem::take(&mut facts.written).resolve(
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
        result
    }
}
