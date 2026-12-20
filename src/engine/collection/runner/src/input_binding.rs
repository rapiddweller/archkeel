// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the inputs that the collectors report against the live tree.

use archkeel_facts::envelope::{source_digest, Input, Reply};
use archkeel_facts::identity::sha256_hex;

use crate::repository::{Over, Root};

/// The largest input that the source tree reads (AD-319); a larger file is no input.
const MAX_INPUT_BYTES: u64 = 4 << 20;

/// Only verified bytes reach the consumer, in path order (AD-450, AD-468).
pub(crate) fn reread(
    root: &Root,
    inputs: &[Input],
    mut verified: impl FnMut(&str, &[u8]),
) -> Result<(), String> {
    let mut inputs: Vec<_> = inputs.iter().collect();
    inputs.sort_by(|left, right| left.path.cmp(&right.path));
    for input in inputs {
        // AD-538: the path of a listing input ends with `/`; its bytes are the sorted names.
        let bytes = if input.path.ends_with('/') {
            root.names_of(&input.path, true)
                .map(|names| names.join("\n").into_bytes())
                .ok_or_else(|| format!("the input {} cannot be read again", input.path))?
        } else {
            match root.read(&input.path, MAX_INPUT_BYTES) {
                Ok(Some((_, bytes))) => bytes,
                Ok(None) | Err(Over(_)) => {
                    return Err(format!("the input {} cannot be read again", input.path))
                }
            }
        };
        if sha256_hex(&bytes) != input.digest {
            return Err(format!("the input {} differs from its digest", input.path));
        }
        verified(&input.path, &bytes);
    }
    Ok(())
}

/// Verify the listing digest after each input matches the live tree.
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
