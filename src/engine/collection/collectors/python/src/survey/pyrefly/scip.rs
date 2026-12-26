// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decode SCIP navigation indexes. Collectors bind occurrences to their own source facts.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::ops::Range;
use std::path::Path;

use protobuf::{CodedInputStream, Message};
use scip::types::{self, descriptor::Suffix, occurrence::Typed_range, PositionEncoding};

use crate::claims::PYREFLY_PRODUCER;
use crate::module::Module;

/// The place of a name: its file and its byte range.
pub(super) type Anchor<'a> = (&'a str, usize, usize);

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
    /// A zero-based line.
    pub(super) line: usize,
    columns: Range<usize>,
    encoding: PositionEncoding,
}

pub(super) fn anchor<'a>(module: &'a Module, occurrence: &Occurrence<'_>) -> Option<Anchor<'a>> {
    let (line, offset) = module.line(occurrence.line)?;
    let bytes = occurrence.bytes(line)?;
    Some((
        module.rel.as_str(),
        offset + bytes.start,
        offset + bytes.end,
    ))
}

impl Index {
    /// Read one binary SCIP index, with a size bound before decoding.
    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|why| why.to_string())?;
        if file.metadata().map_err(|why| why.to_string())?.len() > 256 * 1024 * 1024 {
            return Err("the SCIP index exceeds 256 MiB".to_owned());
        }
        Self::decode(&mut BufReader::new(file))
    }

    fn decode(reader: &mut dyn BufRead) -> Result<Self, String> {
        let mut stream = CodedInputStream::from_buf_read(reader);
        let index = types::Index::parse_from(&mut stream).map_err(|why| why.to_string())?;
        stream.check_eof().map_err(|why| why.to_string())?;
        let tool = index
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.tool_info.as_ref())
            .ok_or("the SCIP index has no producer metadata")?;
        if tool.name != "scip-pyrefly" || format!("pyrefly {}", tool.version) != PYREFLY_PRODUCER {
            return Err(format!(
                "expected a SCIP index from {PYREFLY_PRODUCER}; got {} {}",
                tool.name, tool.version
            ));
        }
        Ok(Self(index))
    }

    /// The documents present in the report.
    pub(super) fn documents(&self) -> impl Iterator<Item = Document<'_>> {
        self.0.documents.iter().map(Document)
    }

    pub(super) fn external_symbols(&self) -> impl Iterator<Item = Symbol<'_>> {
        self.0.external_symbols.iter().map(|row| Symbol {
            name: &row.symbol,
            document: None,
        })
    }
}

impl<'a> Symbol<'a> {
    pub(super) fn is_callable(self) -> bool {
        matches!(self.suffix(), Some(Suffix::Method | Suffix::Type))
    }

    pub(super) fn is_class(self) -> bool {
        self.suffix() == Some(Suffix::Type)
    }

    /// The identity of the class of a member.
    pub(super) fn owner(self) -> Option<&'a str> {
        let end = self.name.rfind('#')? + 1;
        (end < self.name.len()).then(|| &self.name[..end])
    }

    pub(super) fn is(self, identity: &str) -> bool {
        self.name == identity
    }

    /// The last name of a method or a field.
    pub(super) fn member_name(self) -> Option<String> {
        let symbol = scip::symbol::parse_symbol(self.name).ok()?;
        let last = symbol.descriptors.into_iter().next_back()?;
        let member = matches!(
            last.suffix.enum_value().ok()?,
            Suffix::Method | Suffix::Term
        );
        member.then_some(last.name)
    }

    fn suffix(self) -> Option<Suffix> {
        let symbol = scip::symbol::parse_symbol(self.name).ok()?;
        symbol.descriptors.last()?.suffix.enum_value().ok()
    }

    /// The module that holds the symbol.
    pub(super) fn module(self) -> Option<String> {
        let symbol = scip::symbol::parse_symbol(self.name).ok()?;
        Some(symbol.descriptors.into_iter().next()?.name)
    }

    pub(super) fn qualified_name(self) -> Option<String> {
        if self.document.is_some() {
            return None;
        }
        let symbol = scip::symbol::parse_symbol(self.name).ok()?;
        Some(
            symbol
                .descriptors
                .into_iter()
                .map(|part| part.name)
                .collect::<Vec<_>>()
                .join("."),
        )
    }
}

impl<'a> Document<'a> {
    /// Path relative to the index root.
    pub(super) fn path(&self) -> &'a str {
        &self.0.relative_path
    }

    /// A zero-length module marker does not establish source coverage.
    pub(super) fn is_empty(&self) -> bool {
        self.occurrences().next().is_none()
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
    fn rejects_a_tool_or_version_other_than_the_pinned_pyrefly() {
        for (name, version, accepted) in [
            ("scip-pyrefly", "1.5.3", true),
            ("scip-pyrefly", "1.5.4", false),
            ("another-tool", "1.5.3", false),
        ] {
            let index = types::Index {
                metadata: protobuf::MessageField::some(types::Metadata {
                    tool_info: protobuf::MessageField::some(types::ToolInfo {
                        name: name.to_owned(),
                        version: version.to_owned(),
                        ..types::ToolInfo::default()
                    }),
                    ..types::Metadata::default()
                }),
                ..types::Index::default()
            };
            let encoded = index.write_to_bytes().unwrap();
            assert_eq!(Index::decode(&mut encoded.as_slice()).is_ok(), accepted);
        }
    }

    #[test]
    fn a_module_marker_alone_is_not_a_usable_occurrence() {
        let mut document = types::Document {
            position_encoding: PositionEncoding::UTF8CodeUnitOffsetFromLineStart.into(),
            occurrences: vec![types::Occurrence {
                symbol: "scip-python python pkg . mod/".to_owned(),
                range: vec![0, 0, 0],
                ..types::Occurrence::default()
            }],
            ..types::Document::default()
        };
        assert!(Document(&document).is_empty());

        document.occurrences.push(types::Occurrence {
            symbol: "scip-python python external . read().".to_owned(),
            range: vec![0, 0, 4],
            ..types::Occurrence::default()
        });
        assert!(!Document(&document).is_empty());
    }

    #[test]
    fn converts_unicode_columns() {
        let index = Index(types::Index {
            documents: vec![types::Document {
                relative_path: "mod.py".to_owned(),
                position_encoding: PositionEncoding::UTF32CodeUnitOffsetFromLineStart.into(),
                occurrences: vec![types::Occurrence {
                    symbol: "scip-python python pkg . mod/read().".to_owned(),
                    range: vec![0, 2, 6],
                    ..types::Occurrence::default()
                }],
                ..types::Document::default()
            }],
            ..types::Index::default()
        });
        let document = index.documents().next().unwrap();
        let occurrence = document.occurrences().next().unwrap();
        assert_eq!(document.path(), "mod.py");
        assert_eq!(occurrence.bytes("é read"), Some(3..7));
    }
}
