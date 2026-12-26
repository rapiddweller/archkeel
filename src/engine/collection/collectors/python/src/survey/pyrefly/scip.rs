// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decode SCIP navigation indexes. Collectors bind occurrences to their own source facts.

use std::fs::File;
use std::io::BufReader;
use std::ops::Range;
use std::path::Path;

use protobuf::{CodedInputStream, Enum, Message};
use scip::types::{self, occurrence::Typed_range, PositionEncoding, SymbolRole};

/// A report whose occurrences keep the encoding of their source document.
pub(super) struct Index(types::Index);

/// One document in the report.
pub(super) struct Document<'a>(&'a types::Document);

/// A symbol identity. Local identities are valid only in their document.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Symbol<'a> {
    name: &'a str,
    document: Option<&'a str>,
}

/// A definition or reference to a symbol, with a zero-based source range.
pub(super) struct Occurrence<'a> {
    /// Symbol named by the occurrence.
    pub(super) symbol: Symbol<'a>,
    /// Whether this occurrence declares the symbol.
    pub(super) definition: bool,
    /// A zero-based line.
    pub(super) line: usize,
    columns: Range<usize>,
    encoding: PositionEncoding,
}

impl Index {
    /// Read one binary SCIP index, with a size bound before decoding.
    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|why| why.to_string())?;
        if file.metadata().map_err(|why| why.to_string())?.len() > 256 * 1024 * 1024 {
            return Err("the SCIP index exceeds 256 MiB".to_owned());
        }
        let mut reader = BufReader::new(file);
        let mut stream = CodedInputStream::from_buf_read(&mut reader);
        let index = types::Index::parse_from(&mut stream).map_err(|why| why.to_string())?;
        stream.check_eof().map_err(|why| why.to_string())?;
        Ok(Self(index))
    }

    /// The documents present in the report.
    pub(super) fn documents(&self) -> impl Iterator<Item = Document<'_>> {
        self.0.documents.iter().map(Document)
    }
}

impl<'a> Document<'a> {
    /// Path relative to the index root.
    pub(super) fn path(&self) -> &'a str {
        &self.0.relative_path
    }

    /// Single-line occurrences with an explicit position encoding.
    pub(super) fn occurrences(&self) -> impl Iterator<Item = Occurrence<'a>> {
        let path = self.path();
        let encoding = self.0.position_encoding.enum_value().ok();
        self.0.occurrences.iter().filter_map(move |site| {
            let encoding = encoding?;
            if site.symbol.is_empty() || encoding == PositionEncoding::UnspecifiedPositionEncoding {
                return None;
            }
            let (line, start, end) = match &site.typed_range {
                Some(Typed_range::SingleLineRange(range)) => {
                    (range.line, range.start_character, range.end_character)
                }
                None => match site.range[..] {
                    [line, start, end] => (line, start, end),
                    [line, start, last, end] if line == last => (line, start, end),
                    _ => return None,
                },
                _ => return None,
            };
            if end <= start {
                return None;
            }
            Some(Occurrence {
                symbol: Symbol {
                    name: &site.symbol,
                    document: scip::symbol::is_local_symbol(&site.symbol).then_some(path),
                },
                definition: site.symbol_roles & SymbolRole::Definition.value() != 0,
                line: usize::try_from(line).ok()?,
                columns: usize::try_from(start).ok()?..usize::try_from(end).ok()?,
                encoding,
            })
        })
    }
}

impl Occurrence<'_> {
    /// Convert the occurrence's columns to UTF-8 byte offsets within its source line.
    pub(super) fn bytes(&self, line: &str) -> Option<Range<usize>> {
        if self.encoding == PositionEncoding::UTF8CodeUnitOffsetFromLineStart || line.is_ascii() {
            return line.get(self.columns.clone()).map(|_| self.columns.clone());
        }
        let mut start = None;
        let mut column = 0;
        for (byte, ch) in line
            .char_indices()
            .chain(std::iter::once((line.len(), '\0')))
        {
            if column == self.columns.start {
                start = Some(byte);
            }
            if column == self.columns.end {
                return Some(start?..byte);
            }
            column += match self.encoding {
                PositionEncoding::UTF8CodeUnitOffsetFromLineStart => ch.len_utf8(),
                PositionEncoding::UTF16CodeUnitOffsetFromLineStart => ch.len_utf16(),
                PositionEncoding::UTF32CodeUnitOffsetFromLineStart => 1,
                PositionEncoding::UnspecifiedPositionEncoding => return None,
            };
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_an_import_and_converts_unicode_columns() {
        let index = Index(types::Index {
            documents: vec![types::Document {
                relative_path: "mod.py".to_owned(),
                position_encoding: PositionEncoding::UTF32CodeUnitOffsetFromLineStart.into(),
                occurrences: vec![types::Occurrence {
                    symbol: "scip-python python pkg . mod/read().".to_owned(),
                    range: vec![0, 2, 6],
                    symbol_roles: SymbolRole::Import.value(),
                    ..types::Occurrence::default()
                }],
                ..types::Document::default()
            }],
            ..types::Index::default()
        });
        let document = index.documents().next().unwrap();
        let occurrence = document.occurrences().next().unwrap();
        assert_eq!(document.path(), "mod.py");
        assert!(!occurrence.definition);
        assert_eq!(occurrence.bytes("é read"), Some(3..7));
    }
}
