// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Find where javac can read other tokens than the grammar. Javac translates Unicode escapes
//! before it reads tokens (JLS 3.3) and ends a line at a CR alone (JLS 3.4). The grammar does
//! neither.

use tree_sitter::Tree;

/// The token around a written character, as the grammar read it.
#[derive(Clone, Copy)]
enum Place {
    Code,
    LineComment,
    BlockComment,
    String,
    Character,
}

/// The offset of the first escape or CR that can change a token or a later escape, or None. Up to
/// that offset the grammar and javac read the same tokens, so the grammar decides its place.
pub(crate) fn first_uncertain(tree: &Tree, source: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut backslashes = 0;
    for (at, &byte) in bytes.iter().enumerate() {
        // An escape starts only at a backslash after an even number of backslashes.
        let escape = byte == b'u' && backslashes % 2 == 1;
        backslashes = if byte == b'\\' { backslashes + 1 } else { 0 };
        let (start, changes) = if escape {
            // A malformed escape stops javac. Assume that it can change everything after it.
            let value = escaped(&bytes[at..]);
            (
                at - 1,
                value.is_none_or(|value| can_change(place(tree, at - 1), value)),
            )
        } else if byte == b'\r' && bytes.get(at + 1) != Some(&b'\n') {
            // The grammar reads a CR alone as space, so only a token that a line ends can change.
            let place = place(tree, at);
            (at, !matches!(place, Place::Code | Place::BlockComment))
        } else {
            continue;
        };
        if changes {
            return Some(start);
        }
    }
    None
}

/// The character of the escape that starts with `u+` in `rest`, or None if it is malformed.
fn escaped(rest: &[u8]) -> Option<u32> {
    let digits = rest.get(rest.iter().take_while(|&&byte| byte == b'u').count()..)?;
    let digits = std::str::from_utf8(digits.get(..4)?).ok()?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

/// Whether the character can end or change the token at its place. An escaped backslash counts
/// at each place: javac counts it before a written backslash, so it can make a later escape live.
/// A text block is a string, so a line terminator in it counts too: stricter than javac.
fn can_change(place: Place, value: u32) -> bool {
    const LINE_FEED: u32 = 0x0a;
    const CARRIAGE_RETURN: u32 = 0x0d;
    const QUOTE: u32 = 0x22;
    const APOSTROPHE: u32 = 0x27;
    const ASTERISK: u32 = 0x2a;
    const SLASH: u32 = 0x2f;
    const BACKSLASH: u32 = 0x5c;
    match place {
        Place::Code => true,
        Place::LineComment => matches!(value, LINE_FEED | CARRIAGE_RETURN | BACKSLASH),
        Place::BlockComment => matches!(value, ASTERISK | SLASH | BACKSLASH),
        Place::String => matches!(value, QUOTE | BACKSLASH | LINE_FEED | CARRIAGE_RETURN),
        Place::Character => matches!(value, APOSTROPHE | BACKSLASH | LINE_FEED | CARRIAGE_RETURN),
    }
}

fn place(tree: &Tree, offset: usize) -> Place {
    let mut cursor = tree.walk();
    while cursor.goto_first_child_for_byte(offset).is_some() {
        let node = cursor.node();
        if node.start_byte() > offset {
            break;
        }
        match node.kind() {
            "line_comment" => return Place::LineComment,
            "block_comment" => return Place::BlockComment,
            "string_literal" => return Place::String,
            "character_literal" => return Place::Character,
            _ => {}
        }
    }
    Place::Code
}

#[cfg(test)]
#[path = "../tests/unit/escapes_tests.rs"]
mod tests;
