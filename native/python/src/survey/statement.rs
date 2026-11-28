// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The hash of the statement that holds a trojan horse site (AD-1480). A contract that states it
//! declares this code, not only a name in a scope: an edit of the code makes the declaration
//! unmatched, and an edit above it does not.

use archkeel_facts::identity::sha256_hex;

/// The first 16 hex digits of the SHA-256 of the tokens of `text`, in one line: whitespace,
/// line breaks and comments do not change it, and each other token does.
pub(super) fn hash(text: &str) -> String {
    let tokens: Vec<&str> = crate::parse::code_tokens(text)
        .into_iter()
        .filter_map(|range| text.get(range))
        .collect();
    sha256_hex(tokens.join("\u{1f}").as_bytes())[..16].to_owned()
}

#[cfg(test)]
mod tests {
    use super::hash;

    #[test]
    fn whitespace_and_comments_do_not_change_it_and_code_does() {
        let site = hash("eval('1+1')");
        assert_eq!(site, hash("eval(  '1+1'  # a formula\n)"));
        assert_ne!(site, hash("eval(input())"));
        assert_ne!(site, hash("eval('1+2')"));
        assert_eq!(site.len(), 16);
    }
}
