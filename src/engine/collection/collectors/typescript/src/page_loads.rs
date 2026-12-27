// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Admit script contexts from scanned HTML and retain the compiler's page-load evidence.

use archkeel_facts::envelope::{Evidence, Reply};
use archkeel_facts::identity::outside_script_id;
use archkeel_facts::page_load::{PageLoad, PageLoadTarget, PageWrite};
use archkeel_facts::request::TypeScriptAssembly;
use archkeel_facts::{GapFact, Record};
use archkeel_source::SourceTree;
use serde::Serialize;
use std::sync::Arc;

use crate::assembly::{self, Assembly, ManifestInput};
use crate::outside_page::{PageScript, is_html, script_sources};
use crate::runtime::Operation;

pub(crate) struct PageInput {
    pub(crate) path: String,
    pub(crate) digest: Option<String>,
    pub(crate) state: PageState,
    pub(crate) assembly: Option<ManifestInput>,
}

pub(crate) enum PageState {
    Observed {
        loads: Vec<Script>,
        gaps: Vec<i64>,
        documents: Vec<i64>,
        base_uncertain: bool,
        import_map: bool,
        admission_incomplete: bool,
        other_code: bool,
    },
    Svg {
        other_code: bool,
    },
    Unreadable,
    Undecodable,
}

pub(crate) struct Script {
    pub(crate) offset: usize,
    pub(crate) line: i64,
    pub(crate) module: bool,

    pub(crate) code: ScriptCode,
}

pub(crate) enum ScriptCode {
    Url {
        url: String,
    },
    Inline {
        body: std::ops::Range<usize>,
        prefix_lines: usize,
    },
}

pub(crate) fn page_inputs(
    source_tree: &mut SourceTree,
    pages: &[String],
    assembly: Option<&TypeScriptAssembly>,
) -> Vec<PageInput> {
    pages
        .iter()
        .map(|path| {
            let data = source_tree.capture(path);
            let state = match data {
                Some(ref bytes) if std::str::from_utf8(bytes).is_err() => PageState::Undecodable,
                Some(ref bytes) => states(path, bytes),
                None => PageState::Unreadable,
            };
            PageInput {
                path: path.clone(),
                digest: source_tree.input_digest(path).map(str::to_owned),
                state,
                assembly: assembly
                    .filter(|a| a.page == *path && is_html(path))
                    .and_then(|a| assembly::manifest(source_tree, &a.manifest)),
            }
        })
        .collect()
}

fn states(path: &str, data: &[u8]) -> PageState {
    if !is_html(path) {
        // SVG can share script-capable markup with HTML, but is a separate document context.
        return PageState::Svg {
            other_code: markup_with_code(data, true),
        };
    }
    let newlines: Vec<_> = data
        .iter()
        .enumerate()
        .filter_map(|(index, &byte)| (byte == b'\n').then_some(index))
        .collect();
    let line = |offset| {
        i64::try_from(newlines.partition_point(|end| *end < offset)).unwrap_or_default() + 1
    };
    let parsed = script_sources(data);
    let loads = parsed
        .loaded
        .into_iter()
        .map(|(offset, script)| {
            let (module, code) = match script {
                PageScript::Source { module, url } => (module, ScriptCode::Url { url }),
                PageScript::Inline {
                    module,
                    prefix_lines,
                    body,
                } => (module, ScriptCode::Inline { body, prefix_lines }),
            };
            Script {
                offset,
                line: line(offset),
                module,
                code,
            }
        })
        .collect();
    PageState::Observed {
        loads,
        gaps: parsed.gaps.into_iter().map(line).collect(),
        documents: parsed.documents.into_iter().map(line).collect(),
        base_uncertain: parsed.base_uncertain,
        import_map: parsed.import_map,
        admission_incomplete: parsed.admission_incomplete,
        other_code: parsed
            .markup
            .into_iter()
            .any(|range| markup_with_code(&data[range], false)),
    }
}

fn markup_with_code(text: &[u8], script_element: bool) -> bool {
    let lower = text.to_ascii_lowercase();
    let squeezed: Vec<u8> = lower
        .iter()
        .copied()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let has = |needle: &[u8]| squeezed.windows(needle.len()).any(|part| part == needle);
    (script_element && has(b"<script"))
        || [
            b"javascript:".as_slice(),
            b"srcdoc",
            b"data:text/",
            b"data:application/",
            b"data:image/svg",
        ]
        .into_iter()
        .any(has)
        || ((!script_element || has(b"script"))
            && [b"&#".as_slice(), b"&colon", b"&tab;", b"&newline;"]
                .into_iter()
                .any(has))
        || lower.windows(3).enumerate().any(|(at, window)| {
            if !window.starts_with(b"on")
                || !at
                    .checked_sub(1)
                    .map(|i| lower[i])
                    .is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'"' | b'\'' | b'/'))
            {
                return false;
            }
            let letters = lower[at + 2..]
                .iter()
                .take_while(|b| b.is_ascii_alphabetic())
                .count();
            letters != 0
                && lower[at + 2 + letters..]
                    .iter()
                    .find(|b| !b.is_ascii_whitespace())
                    == Some(&b'=')
        })
}

#[derive(Serialize)]
pub(crate) struct Pages {
    pub(crate) loads: Vec<Load>,
    pub(crate) assembly: Option<Assembly>,
}

#[derive(Serialize)]
pub(crate) struct Load {
    pub(crate) page: String,
    pub(crate) source: String,
    pub(crate) line: i64,
    pub(crate) url: Option<String>,
    pub(crate) target: Arc<Target>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Target {
    File {
        path: String,
        identity: String,
        writes: Vec<Write>,
    },
    Inline {
        writes: Vec<Write>,
    },
    Unresolved {
        reason: String,
    },
}

#[derive(Serialize)]
pub(crate) struct Write {
    pub(crate) position: [usize; 3],
    pub(crate) line: i64,
    pub(crate) operation: Option<Operation>,
}

impl Write {
    fn fact(&self, path: &str, identity: &str) -> PageWrite {
        let [tag, start, end] = self.position;
        PageWrite {
            id: outside_script_id(identity, &format!("{tag}:{start}:{end}")),
            window_kind: Some(archkeel_facts::data::RuntimeSiteKind::TypescriptOutsideScript),
            line: self.line,
            site: self
                .operation
                .as_ref()
                .and_then(|operation| operation.site(path, "")),
        }
    }
}

impl Pages {
    pub(crate) fn standalone(&self, path: &str) -> bool {
        self.assembly
            .as_ref()
            .and_then(|assembly| assembly.fragments.get(path))
            .is_none_or(|fragment| fragment.standalone)
    }

    pub(crate) fn record_effects(
        &self,
        namespace: &str,
        evidence: &mut Vec<Evidence>,
        gaps: &mut Vec<Record<GapFact>>,
    ) {
        if let Some(assembly) = &self.assembly {
            assembly.record_effects(namespace, evidence, gaps);
        }
    }

    pub(crate) fn record(self, reply: &mut Reply) {
        reply.facts.page_loads = Some(
            self.loads
                .into_iter()
                .map(|load| {
                    let target = match load.target.as_ref() {
                        Target::File {
                            path,
                            identity,
                            writes,
                        } => PageLoadTarget::File {
                            outside_writes: writes
                                .iter()
                                .map(|write| write.fact(path, identity))
                                .collect(),
                            path: path.clone(),
                        },
                        Target::Inline { writes } => PageLoadTarget::Inline {
                            writes: writes
                                .iter()
                                .map(|write| write.fact(&load.page, &load.page))
                                .collect(),
                        },
                        Target::Unresolved { reason } => PageLoadTarget::Unresolved(reason.clone()),
                    };
                    PageLoad {
                        page: load.page,
                        source: load.source,
                        line: load.line,
                        url: load.url,
                        target,
                    }
                })
                .collect(),
        );
    }
}
