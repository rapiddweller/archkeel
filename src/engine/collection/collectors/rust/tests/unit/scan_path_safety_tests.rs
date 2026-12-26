// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

#[test]
fn only_a_use_that_is_not_public_is_restricted() {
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
}
