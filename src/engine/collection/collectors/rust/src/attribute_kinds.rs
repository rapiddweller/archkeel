// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Built-in attributes that keep an item as written:
//! https://doc.rust-lang.org/reference/attributes.html#built-in-attributes-index and, for the names
//! that no macro can shadow, BUILTIN_ATTRIBUTES in compiler/rustc_feature/src/builtin_attrs.rs of
//! https://github.com/rust-lang/rust/tree/1.100.0.

use syn::Path;

const INERT: &str = "ignore should_panic automatically_derived macro_export macro_use
     proc_macro proc_macro_derive proc_macro_attribute allow expect warn deny forbid
     deprecated must_use link link_name link_ordinal no_link repr crate_type no_main
     export_name link_section no_mangle used crate_name inline cold naked no_builtins
     target_feature track_caller instruction_set doc no_std no_implicit_prelude path
     recursion_limit type_length_limit panic_handler windows_subsystem
     debugger_visualizer collapse_debuginfo feature non_exhaustive";

pub(crate) fn inert(path: &Path) -> bool {
    path.get_ident()
        .is_some_and(|name| INERT.split_whitespace().any(|inert| name == inert))
}
