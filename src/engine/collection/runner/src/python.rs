// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind Python reply digests to the files of the source tree.

use archkeel_facts::envelope::Reply;
use archkeel_facts::identity::sha256_hex;

use archkeel_source::ReadScope;

use crate::input_binding::reread;
use crate::repository::Root;

/// Bind the Python reply to the ordered paths and bytes in the source tree.
pub(crate) fn bound(root: &Root, scope: &ReadScope, reply: &Reply) -> Result<(), String> {
    let mut source = Vec::new();
    reread(root, scope, &reply.observations().inputs, |path, bytes| {
        source.extend_from_slice(path.as_bytes());
        source.push(0);
        source.extend_from_slice(bytes);
        source.push(0);
    })?;
    if reply.observations().source.source_digest != sha256_hex(&source) {
        return Err("the source digest differs from the inputs".to_owned());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/python_tests.rs"]
mod tests;
