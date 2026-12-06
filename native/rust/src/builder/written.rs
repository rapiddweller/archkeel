// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::door::{SourceTarget, UnresolvedCause, Use, WrittenSites};

use crate::builder::Builder;
use crate::modules::Index;
use crate::site::Site;
use crate::tree::Module;
use crate::type_reach_written::Written;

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
        let mut parsed = Vec::new();
        let mut cite = |file: &str, line, column, end_line| {
            self.cite(
                file,
                &Site {
                    line,
                    column,
                    end_line,
                    excerpt: String::new(),
                },
            )
        };
        for facts in &mut facts {
            let checked = std::mem::take(&mut facts.written);
            let analysis = facts.analysis_written.take();
            result.complete &= facts.analysis_matrix_complete && analysis.is_some();
            let config = &facts.configuration;
            let check = (config.cfg_name(), checked);
            let release = analysis.map(|written| (config.analysis_name(), written));
            for (name, written) in std::iter::once(check).chain(release) {
                let (mut configuration, complete) = written.resolve(
                    &name,
                    &selected,
                    |name, file| index.compiler_owner(name, file),
                    &mut cite,
                );
                mark_target_uses(index, &mut configuration.sites);
                result.complete &= complete;
                result.configurations.push(configuration);
                parsed.push(written);
            }
        }
        // An item that no configuration builds was not examined (AD-2406). Test code is outside the scope. A
        // platform condition is listed and holds no rule. Any other condition holds the rules over its module.
        let (platform, other) = Written::unbuilt(&parsed);
        result.platform_coverage.extend(
            platform
                .into_iter()
                .filter(|gap| selected.contains(gap.file.as_str())),
        );
        for (file, line, column, end_line, cfg) in other {
            let Some(owner) = modules.iter().find(|module| module.rel == file) else {
                continue;
            };
            let evidence = self.cite(
                &file,
                &Site {
                    line,
                    column,
                    end_line,
                    excerpt: cfg,
                },
            );
            if let Some(first) = result.configurations.first_mut() {
                first.sites.push(archkeel_facts::door::Site {
                    source: owner.module.clone(),
                    target_kind: None,
                    other_crate: false,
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
                target_kind: None,
                other_crate: false,
                evidence,
                identity: None,
                used: Use::Unresolved(UnresolvedCause::OutsideModuleTree),
            });
            first.sites.sort_unstable();
        }
        result
    }
}

fn mark_target_uses(index: &Index<'_>, sites: &mut [archkeel_facts::door::Site]) {
    for site in sites {
        if let (Some(SourceTarget::Bin | SourceTarget::BuildScript), Use::Entry { module, .. }) =
            (site.target_kind, &site.used)
        {
            site.other_crate = index.different_targets(&site.source, module);
        }
    }
}

fn dirname(path: &str) -> &str {
    std::path::Path::new(path)
        .parent()
        .and_then(std::path::Path::to_str)
        .unwrap_or_default()
}

fn within(path: &str, directory: &str) -> bool {
    directory.is_empty() || path.starts_with(&format!("{directory}/"))
}
