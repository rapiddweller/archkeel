// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind Python reply digests to the files of the source tree.

use archkeel_facts::envelope::{Input, Reply};
use archkeel_facts::identity::sha256_hex;

use crate::repository::{Over, Root};

/// The largest input that the source tree reads (AD-319); a larger file is no input.
const MAX_INPUT_BYTES: u64 = 4 << 20;

/// Bind the Python reply to the ordered paths and bytes in the source tree.
pub(crate) fn bound(root: &Root, reply: &Reply) -> Result<(), String> {
    let mut source = Vec::new();
    reread(root, reply, Some(&mut source))?;
    if reply.observations().source.source_digest != sha256_hex(&source) {
        return Err("the source digest differs from the inputs".to_owned());
    }
    Ok(())
}

/// Verify every input. Only Python needs the ordered source bytes (AD-450, AD-468).
pub(crate) fn reread(
    root: &Root,
    reply: &Reply,
    mut source: Option<&mut Vec<u8>>,
) -> Result<(), String> {
    let mut inputs: Vec<&Input> = reply.observations().inputs.iter().collect();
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
        if let Some(source) = &mut source {
            source.extend_from_slice(input.path.as_bytes());
            source.push(0);
            source.extend_from_slice(&bytes);
            source.push(0);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/python_tests.rs"]
mod tests;
