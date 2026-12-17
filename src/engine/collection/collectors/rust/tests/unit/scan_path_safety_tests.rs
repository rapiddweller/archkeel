// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

#[test]
fn restricted_uses_do_not_change_conditional_facts() {
    let file = syn::parse_file(
        "pub use a::Public; pub(crate) use a::{Hidden, Renamed as Alias, *}; \
             #[cfg(any())] pub use a::Conditional;",
    )
    .unwrap();
    let facts = super::read(&file, crate::attrs::Scope::default());
    assert_eq!(
        facts.restricted_bindings.into_iter().collect::<Vec<_>>(),
        ["Alias", "Hidden"]
    );
    assert_eq!(
        facts.conditional_bindings.into_iter().collect::<Vec<_>>(),
        ["Conditional"]
    );
    assert!(facts.conditional_globs.is_empty());
}
