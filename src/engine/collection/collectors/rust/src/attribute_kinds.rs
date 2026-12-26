// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Attribute classes from https://doc.rust-lang.org/reference/attributes.html#built-in-attributes-index.
//! Unknown names stay unclassified. Custom derives are never an expansion proof.

use syn::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Inert,
    Cfg,
    Prelude,
    Derive,
    Conditional,
    Unsafe,
}

/// Non-shadowable names: Rust 1.100 compiler/rustc_feature/src/builtin_attrs.rs, BUILTIN_ATTRIBUTES.
/// Macro names: compiler/rustc_builtin_macros/src/lib.rs, register_attr!; `derive` parses paths.
/// Sources: https://github.com/rust-lang/rust/tree/1.100.0/compiler and the reference index above.
/// `cfg` and `cfg_attr` are active, non-macro attributes; `unsafe` is attribute syntax.
const BUILTINS: &[(Kind, &str)] = &[
    (
        Kind::Inert,
        "ignore should_panic automatically_derived macro_export macro_use
         proc_macro proc_macro_derive proc_macro_attribute allow expect warn deny forbid
         deprecated must_use link link_name link_ordinal no_link repr crate_type no_main
         export_name link_section no_mangle used crate_name inline cold naked no_builtins
         target_feature track_caller instruction_set doc no_std no_implicit_prelude path
         recursion_limit type_length_limit panic_handler windows_subsystem
         debugger_visualizer collapse_debuginfo feature non_exhaustive",
    ),
    (Kind::Cfg, "cfg"),
    (
        Kind::Prelude,
        "test bench global_allocator test_case cfg_accessible cfg_eval alloc_error_handler",
    ),
    (Kind::Derive, "derive"),
    (Kind::Conditional, "cfg_attr"),
    (Kind::Unsafe, "unsafe"),
];

pub(crate) fn kind(path: &Path) -> Option<Kind> {
    let name = path.get_ident()?.to_string();
    BUILTINS
        .iter()
        .find_map(|(kind, names)| names.split_whitespace().any(|n| n == name).then_some(*kind))
}
