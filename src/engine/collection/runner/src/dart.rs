// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind Dart reply digests to the files of the source tree (AD-468).

use archkeel_facts::envelope::{source_digest, Reply};

use crate::input_binding::reread;
use crate::repository::Root;

/// Dart binds the listing digest after each input matches the live tree.
pub(crate) fn bound(root: &Root, reply: &Reply) -> Result<(), String> {
    let inputs = &reply.observations().inputs;
    reread(root, inputs, |_, _| {})?;
    if reply.observations().source.source_digest != source_digest(inputs) {
        return Err("the source digest differs from the inputs".to_owned());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/dart_tests.rs"]
mod tests;
