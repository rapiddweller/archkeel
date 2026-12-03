// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The grammar of one file, as `parse.py` reads it.
//!
//! This is the only module that touches the parser. The parser runs inside the collector
//! process, which the host bounds, because it reads untrusted source.

use std::collections::BTreeMap;

use tree_sitter::{Language, Parser, Tree};
use tree_sitter_typescript::{LANGUAGE_TSX, LANGUAGE_TYPESCRIPT};

use crate::kinds::KindMap;
use crate::places::PlaceQuery;
use crate::scan::Kinds;

/// One grammar with the node kinds that import extraction matches.
pub(crate) struct Grammar {
    pub language: Language,
    pub kinds: Kinds,
    /// The kind of each node id, for the syntax walk.
    pub map: KindMap,
    /// Counts the import-bearing nodes with the query of `parse.py`, apart from the walk.
    pub places: PlaceQuery,
}

impl Grammar {
    fn new(language: Language) -> Self {
        Self {
            kinds: Kinds::new(&language),
            map: KindMap::new(&language),
            places: PlaceQuery::new(&language),
            language,
        }
    }
}

/// The parser, the two grammars and their queries, built once for a collection.
pub(crate) struct Parsers {
    parser: Parser,
    typescript: Grammar,
    tsx: Grammar,
    files: BTreeMap<String, (Vec<u8>, Option<Tree>)>,
    #[cfg(test)]
    pub(crate) parse_calls: usize,
}

impl Parsers {
    pub(crate) fn new() -> Self {
        Self {
            parser: Parser::new(),
            typescript: Grammar::new(LANGUAGE_TYPESCRIPT.into()),
            tsx: Grammar::new(LANGUAGE_TSX.into()),
            files: BTreeMap::new(),
            #[cfg(test)]
            parse_calls: 0,
        }
    }

    /// Parse with the grammar without JSX when `typescript` is set, else with the TSX grammar.
    pub(crate) fn parse(
        &mut self,
        typescript: bool,
        data: &[u8],
    ) -> Option<(tree_sitter::Tree, &Grammar)> {
        let grammar = if typescript {
            &self.typescript
        } else {
            &self.tsx
        };
        #[cfg(test)]
        {
            self.parse_calls += 1;
        }
        self.parser.set_language(&grammar.language).ok()?;
        Some((self.parser.parse(data, None)?, grammar))
    }

    pub(crate) fn parse_file(
        &mut self,
        path: &str,
        typescript: bool,
        data: &[u8],
    ) -> Option<(Tree, &Grammar)> {
        if !self.files.contains_key(path) {
            let tree = self.parse(typescript, data).map(|(tree, _)| tree);
            self.files.insert(path.to_owned(), (data.to_vec(), tree));
        }
        let (original, tree) = self.files.get(path)?;
        if original != data {
            return None;
        }
        let tree = tree.clone()?;
        let grammar = if typescript {
            &self.typescript
        } else {
            &self.tsx
        };
        Some((tree, grammar))
    }
}
