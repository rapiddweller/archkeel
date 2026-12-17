// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind Dart reply digests to the files of the source tree (AD-468).

use archkeel_facts::envelope::{source_digest, Reply};

use crate::python::reread;
use crate::repository::Root;

/// Read each input of the reply again (`python::reread`). The source digest of a Dart reply is
/// the digest of its input listing, so it must agree with the inputs that were read again.
pub(crate) fn bound(root: &Root, reply: &Reply) -> Result<(), String> {
    reread(root, reply, None)?;
    if reply.observations().source.source_digest != source_digest(&reply.observations().inputs) {
        return Err("the source digest differs from the inputs".to_owned());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/dart_tests.rs"]
mod tests;
